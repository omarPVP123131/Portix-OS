"""[T-010] PKI determinista: claves derivadas de semilla fija y firma RFC 6979.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, subprocess
from pathlib import Path
from .common import log
from .reproducible import _ruta_openssl


# ─────────────────────────────────────────────────────────────────────────────
# [T-010] PKI determinista: claves derivadas de semilla fija y firma RFC 6979
#
# `openssl genpkey`/`ecparam` usan el CSPRNG (clave distinta por construccion) y
# `x509 -req` firma ECDSA con nonce aleatorio (firma de longitud variable), asi que
# los PEM del almacen de pruebas cambiaban entre construcciones. Aqui la clave se
# deriva de una semilla fija y la firma se recalcula con el nonce determinista de
# RFC 6979. openssl sigue redactando el certificado: solo se reemplaza la firma.
# ─────────────────────────────────────────────────────────────────────────────

_P256_P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
_P256_A = _P256_P - 3
_P256_B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
_P256_N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
_P256_GX = 0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296
_P256_GY = 0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5


def _p256_sumar(p1, p2):
    """[T-010] Suma de puntos en P-256 (coordenadas afines)."""
    if p1 is None:
        return p2
    if p2 is None:
        return p1
    (x1, y1), (x2, y2) = p1, p2
    if x1 == x2 and (y1 + y2) % _P256_P == 0:
        return None
    if p1 == p2:
        lam = (3 * x1 * x1 + _P256_A) * pow(2 * y1, -1, _P256_P) % _P256_P
    else:
        lam = (y2 - y1) * pow(x2 - x1, -1, _P256_P) % _P256_P
    x3 = (lam * lam - x1 - x2) % _P256_P
    return (x3, (lam * (x1 - x3) - y1) % _P256_P)


def _p256_multiplicar(k, punto):
    """[T-010] Multiplicacion escalar en P-256 (doble y suma)."""
    resultado, base = None, punto
    while k:
        if k & 1:
            resultado = _p256_sumar(resultado, base)
        base = _p256_sumar(base, base)
        k >>= 1
    return resultado


def _rfc6979_nonce(clave_privada: int, mensaje: bytes) -> int:
    """[T-010] Nonce determinista de RFC 6979 (HMAC-SHA256, P-256)."""
    import hashlib as _h, hmac as _hm
    x = clave_privada.to_bytes(32, "big")
    h1 = _h.sha256(mensaje).digest()
    v, k = b"\x01" * 32, b"\x00" * 32
    k = _hm.new(k, v + b"\x00" + x + h1, _h.sha256).digest()
    v = _hm.new(k, v, _h.sha256).digest()
    k = _hm.new(k, v + b"\x01" + x + h1, _h.sha256).digest()
    v = _hm.new(k, v, _h.sha256).digest()
    while True:
        v = _hm.new(k, v, _h.sha256).digest()
        candidato = int.from_bytes(v, "big")
        if 1 <= candidato < _P256_N:
            return candidato
        k = _hm.new(k, v + b"\x00", _h.sha256).digest()
        v = _hm.new(k, v, _h.sha256).digest()


def _der_len(n: int) -> bytes:
    """[T-010] Longitud DER (forma corta o larga)."""
    if n < 0x80:
        return bytes([n])
    b = n.to_bytes((n.bit_length() + 7) // 8, "big")
    return bytes([0x80 | len(b)]) + b


def _der_entero(v: int) -> bytes:
    """[T-010] INTEGER DER con signo positivo."""
    b = v.to_bytes(max(1, (v.bit_length() + 7) // 8), "big")
    if b[0] & 0x80:
        b = b"\x00" + b
    return b"\x02" + _der_len(len(b)) + b


def _der_secuencia(cuerpo: bytes) -> bytes:
    """[T-010] SEQUENCE DER."""
    return b"\x30" + _der_len(len(cuerpo)) + cuerpo


def _firmar_p256(clave_privada: int, tbs: bytes) -> bytes:
    """[T-010] Firma DER (r,s) de `tbs` con ECDSA P-256 y nonce RFC 6979."""
    import hashlib as _h
    e = int.from_bytes(_h.sha256(tbs).digest(), "big")
    k = _rfc6979_nonce(clave_privada, tbs)
    punto = _p256_multiplicar(k, (_P256_GX, _P256_GY))
    r = punto[0] % _P256_N
    if r == 0:
        raise ValueError("nonce degenerado")
    s = (pow(k, -1, _P256_N) * (e + r * clave_privada)) % _P256_N
    if s > _P256_N // 2:
        s = _P256_N - s
    return _der_secuencia(_der_entero(r) + _der_entero(s))


def _d_de_semilla(semilla: str) -> int:
    """[T-010] Escalar P-256 asociado a una semilla fija."""
    import hashlib as _h
    return (int.from_bytes(_h.sha256(("portix-pki:" + semilla).encode()).digest(), "big")
            % (_P256_N - 1)) + 1


def _es_primo(n: int) -> bool:
    """[T-010] Miller-Rabin (bases fijas) para los primos de la CA RSA."""
    if n < 2:
        return False
    for p in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        if n % p == 0:
            return n == p
    d, r = n - 1, 0
    while d % 2 == 0:
        d //= 2
        r += 1
    for a in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        x = pow(a, d, n)
        if x in (1, n - 1):
            continue
        for _ in range(r - 1):
            x = x * x % n
            if x == n - 1:
                break
        else:
            return False
    return True


def _clave_fija(salida, semilla: str, curva: bool = False) -> bool:
    """[T-010] Deriva una clave TLS determinista a partir de una semilla fija.

    Material exclusivo del laboratorio (runners de QEMU): no protege nada fuera de
    la imagen de pruebas, pero deja de cambiar entre construcciones.
    """
    import hashlib as _h
    try:
        semilla_b = _h.sha256(("portix-pki:" + semilla).encode()).digest()
        # La identidad se decide por lo que PIDE el llamante (`curva=False`), no por el
        # nombre: "client-ed25519" no empieza por "ed" y salia P-256 mientras el
        # servidor mTLS esperaba Ed25519 (CertificateVerify ilegible).
        if not curva and "ed25519" in semilla:
            # Ed25519: PKCS#8 con la semilla de 32 bytes (RFC 8410).
            der = bytes.fromhex("302e020100300506032b657004220420") + semilla_b[:32]
            import base64 as _b64
            Path(salida).write_bytes(b"-----BEGIN PRIVATE KEY-----\n"
                                     + _b64.encodebytes(der)
                                     + b"-----END PRIVATE KEY-----\n")
            Path(salida).chmod(0o600)
            return True
        if curva:
            d = _d_de_semilla(semilla)
            # ECPrivateKey { version, privateKey, [0] { OID prime256v1 } }. El OID
            # importa: "2b8104000a" es secp256k1 y produce una clave que NO valida
            # con las firmas P-256 (fallo silencioso y dificil de ver).
            oid_curva = bytes([0x06, 0x08]) + bytes.fromhex("2a8648ce3d030107")
            interno = (bytes([0x02, 0x01, 0x01])
                       + bytes([0x04, 0x20]) + d.to_bytes(32, "big")
                       + bytes([0xA0 | 0]) + _der_len(len(oid_curva)) + oid_curva)  # [0] CONSTRUIDO
            der = bytes([0x30]) + _der_len(len(interno)) + interno
            # openssl no lee DER desde /dev/stdin: hace falta un fichero real.
            import tempfile as _tf
            with _tf.NamedTemporaryFile(suffix=".der", delete=False) as _tmp:
                _tmp.write(der)
                _ruta_der = _tmp.name
            r = subprocess.run([_ruta_openssl(), "ec", "-inform", "DER", "-in", _ruta_der,
                                "-out", str(salida)], capture_output=True)
            try:
                os.unlink(_ruta_der)
            except OSError:
                pass
            if r.returncode != 0:
                log(f"[WARN]  openssl rechazo la clave EC {Path(salida).name}: "
                    f"{r.stderr.decode('utf-8', 'replace').strip()[:160]}")
            return r.returncode == 0
        # RSA: dos primos fijos de 1024 bits -> modulo de 2048.
        primo = (1 << 1023) + 643
        while not _es_primo(primo):
            primo += 2
        d1 = primo
        primo += 2
        while not (_es_primo(primo) and primo != d1):
            primo += 2
        d2 = primo
        e, n = 65537, d1 * d2
        d = pow(e, -1, (d1 - 1) * (d2 - 1))
        cuerpo = (_der_entero(0) + _der_entero(n) + _der_entero(e) + _der_entero(d)
                  + _der_entero(d1) + _der_entero(d2) + _der_entero(d % (d1 - 1))
                  + _der_entero(d % (d2 - 1)) + _der_entero(pow(d2, -1, d1)))
        der = _der_secuencia(cuerpo)
        import base64 as _b64
        Path(salida).write_bytes(b"-----BEGIN RSA PRIVATE KEY-----\n"
                                 + _b64.encodebytes(der)
                                 + b"-----END RSA PRIVATE KEY-----\n")
        Path(salida).chmod(0o600)
        return True
    except Exception as exc:
        log(f"[WARN]  no se pudo derivar la clave {Path(salida).name}: {exc}")
        return False


def _refirmar_certificado_pem(ruta_pem, d: int) -> bool:
    """[T-010] Sustituye la firma de un certificado PEM por ECDSA determinista.

    openssl redacta el certificado (nombres, extensiones, SAN, AKI: todo lo que es
    facil equivocar a mano) pero firma con un nonce ALEATORIO, de modo que el mismo
    contenido daba PEM distintos en cada construccion. Aqui se copia el TBS tal cual
    lo emitio openssl y solo se recalcula la firma con RFC 6979, determinista por
    definicion. El certificado sigue siendo valido: cambia solo el nonce.
    """
    import base64 as _b64
    try:
        texto = Path(ruta_pem).read_text()
        ini = texto.index("-----BEGIN CERTIFICATE-----") + len("-----BEGIN CERTIFICATE-----")
        fin = texto.index("-----END CERTIFICATE-----")
        der = _b64.b64decode("".join(texto[ini:fin].split()))
        if not der or der[0] != 0x30:
            return False

        def _tlv(b, pos):
            """(inicio del CONTENIDO, longitud) del TLV cuya etiqueta esta en `pos`."""
            p = pos + 1
            if b[p] & 0x80:
                n = b[p] & 0x7F
                return p + 1 + n, int.from_bytes(b[p + 1:p + 1 + n], "big")
            return p + 1, b[p]

        cont, _ = _tlv(der, 0)                        # contenido del Certificate
        tbs_cont, tbs_largo = _tlv(der, cont)         # TBSCertificate
        # el TBS se copia LITERAL, con su propia cabecera TLV (no se reencodea)
        tbs_tlv = der[cont:cont + 1 + (tbs_cont - cont - 1) + tbs_largo]
        firma = _firmar_p256(d, tbs_tlv)
        alg = bytes([0x30, 0x0A, 0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02])
        bits = b"\x03" + _der_len(len(firma) + 1) + b"\x00" + firma
        nuevo = _der_secuencia(tbs_tlv + alg + bits)
        Path(ruta_pem).write_text("-----BEGIN CERTIFICATE-----\n"
                                  + _b64.encodebytes(nuevo).decode()
                                  + "-----END CERTIFICATE-----\n")
        return True
    except Exception as exc:
        log(f"[WARN]  no se pudo refirmar {Path(ruta_pem).name}: {exc}")
        return False
