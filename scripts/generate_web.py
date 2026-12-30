#!/usr/bin/env python3
"""Genera los datos vivos de la web estática (``web/``) sin un framework.

Fuente de verdad:
- ``docs/estado.json``: versión publicada, versión en desarrollo y última
  certificación completa (total, fallos, commit).
- ``kernel/src/version.rs``: la preversión exacta que se ve en las capturas
  (``2.2.0-alpha.N``), si el fichero existe.
- ``SHA256SUMS`` y ``LEEME-ARTEFACTOS.md`` de la release publicada: hashes y
  tamaños de cada artefacto. Por defecto se descargan de la release; con
  ``--sha256sums``/``--leeme`` se leen de ficheros locales (pruebas).

Qué reescribe en los HTML de ``web/``:
- la versión publicada en URLs de release y textos «vX.Y.Z»;
- la preversión (``x.y.z-alpha.N``) y el atributo ``data-dev-version``;
- el total certificado (``N/N/fallos``) y su commit (en la frase «en el commit …»);
- dentro de cada tarjeta con ``data-artifact``: tamaño, hash visible,
  ``data-copy`` y nombre del fichero fuente (con ``{version}`` vía la publicada);
- el token ``?v=`` de ``styles.css``/``app.js`` (sha256[:12] del fichero).

Lo ejecuta el workflow de Pages antes de subir el artefacto. Sin red y sin
ficheros locales falla con un error claro en vez de publicar datos viejos.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO = "omarPVP123131/Portix-OS"
RELEASE_URL = "https://github.com/{repo}/releases/download/v{pub}/{name}"

ARTIFACT_RE = re.compile(r'<article class="artifact-card" data-artifact="([^"]+)"[^>]*>.*?</article>', re.S)
SIZE_RE = re.compile(r"Tamaño publicado · [^<]+")
HASH_CODE_RE = re.compile(r'(<code class="hash-value">)[^<]*')
HASH_COPY_RE = re.compile(r'data-copy="[0-9a-f]{64}"')
H3_RE = re.compile(r"<h3>[^<]+</h3>")


SPANISH_MONTHS = ["ene", "feb", "mar", "abr", "may", "jun",
            "jul", "ago", "sep", "oct", "nov", "dic"]


def cert_date_es(iso: str) -> str:
    """'2026-12-29' -> '29 dic 2026'; cadena no ISO -> '' (sin fecha)."""
    m = re.match(r"^(\d{4})-(\d{2})-(\d{2})$", iso or "")
    if not m:
        return ""
    year, month, day = (int(g) for g in m.groups())
    if not 1 <= month <= 12:
        return ""
    return f"{day} {SPANISH_MONTHS[month - 1]} {year}"


def load_state(root: Path = ROOT) -> dict:
    return json.loads((root / "docs" / "estado.json").read_text(encoding="utf-8"))


def dev_version(root: Path, state: dict) -> str:
    """Preversión exacta: el kernel manda; si no está, la base de estado.json."""
    vrs = root / "kernel" / "src" / "version.rs"
    if vrs.is_file():
        m = re.search(r'PORTIX_VERSION: &str = "([^"]+)"', vrs.read_text(encoding="utf-8"))
        if m:
            return m.group(1)
    return str(state["version_in_development"])


def parse_sha256sums(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        m = re.match(r"^([0-9a-f]{64})\s+(.+)$", line.strip())
        if m:
            out[m.group(2).strip().lstrip("*")] = m.group(1)
    return out


def parse_leeme_sizes(text: str) -> dict[str, str]:
    """Tabla «| `fichero` | 10.8 MB | uso |» del LEEME de la release."""
    out: dict[str, str] = {}
    for name, size in re.findall(
            r"\|\s*`?([^|`]+)`?\s*\|\s*([0-9]+(?:[.,][0-9]+)?\s*(?:MB|KB|GB|B))\s*\|", text):
        out[name.strip()] = size.strip()
    return out


def fetch(url: str) -> str:
    req = urllib.request.Request(url, headers={"User-Agent": "portix-web-generator"})
    with urllib.request.urlopen(req, timeout=60) as resp:  # noqa: S310 (URL de la propia release)
        return resp.read().decode("utf-8", errors="replace")


def cache_token(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:12]


def render(text: str, ctx: dict) -> str:
    pub = ctx["published"]
    dev = ctx["development"]
    cert = ctx["certification"]
    total, failures = int(cert["total"]), int(cert["failures"])
    hashes, sizes = ctx["hashes"], ctx["sizes"]

    def artifact_repl(m: re.Match) -> str:
        block = m.group(0)
        name = m.group(1).replace("{version}", pub)
        digest = hashes.get(name)
        if digest:
            block = HASH_CODE_RE.sub(r"\g<1>" + digest, block, count=1)
            block = HASH_COPY_RE.sub('data-copy="' + digest + '"', block, count=1)
        size = sizes.get(name)
        if size:
            block = SIZE_RE.sub("Tamaño publicado · " + size, block, count=1)
        block = H3_RE.sub("<h3>" + name + "</h3>", block, count=1)
        return block

    text = ARTIFACT_RE.sub(artifact_repl, text)
    # Preversión exacta (cubre también data-dev-version="…").
    text = re.sub(r"\d+\.\d+\.\d+-(?:alpha|rc)\.\d+", dev, text)
    # Versión publicada: prefijo v y nombre «Portix OS X.Y.Z», más ficheros fuente.
    # El lookahead evita morder la preversión («Portix OS 2.2.0-alpha.19»).
    text = re.sub(r"v\d+\.\d+\.\d+(?![\w.-])", "v" + pub, text)
    text = re.sub(r"(Portix OS )\d+\.\d+\.\d+(?![\w.-])", r"\g<1>" + pub, text)
    text = re.sub(r"portix-os-\d+\.\d+\.\d+-src", "portix-os-" + pub + "-src", text)
    # Certificación: total N/N/fallos, commit citado (con fecha si estado.json
    # la trae: «en el commit 6de31c4 (29 dic 2026)») y enlace al commit completo.
    text = re.sub(r"(?<![\d.])\d{4}/\d{4}/\d+(?!\d)", f"{total}/{total}/{failures}", text)
    date_txt = cert_date_es(str(cert.get("date", "")))
    commit_txt = "en el commit " + str(cert["commit"])[:7] + (f" ({date_txt})" if date_txt else "")
    text = re.sub(r"en el commit [0-9a-f]{7,40}(?:\s*\([^)]*\))?", commit_txt, text)
    text = re.sub(r"/commit/[0-9a-f]{40}", "/commit/" + str(cert["commit"]), text)
    # Tokens de caché de CSS/JS.
    for fname, token in ctx.get("tokens", {}).items():
        text = text.replace("?", "?", 0)  # no-op explícito: el patrón va justo debajo
        text = re.sub(r"(" + re.escape(fname) + r")\?v=[0-9a-f]+",
                      lambda mm: mm.group(1) + "?v=" + token, text)
    return text


def artifact_keys(web_dir: Path) -> set[str]:
    keys: set[str] = set()
    for html in sorted(web_dir.rglob("*.html")):
        for key in ARTIFACT_RE.findall(html.read_text(encoding="utf-8")):
            keys.add(key)
    return keys


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--web-dir", type=Path, default=ROOT / "web")
    ap.add_argument("--sha256sums", type=Path, help="SHA256SUMS local (por defecto: la release)")
    ap.add_argument("--leeme", type=Path, help="LEEME-ARTEFACTOS.md local (por defecto: la release)")
    args = ap.parse_args(argv)

    state = load_state()
    pub = str(state["version_published"])
    hashes_text = (args.sha256sums.read_text(encoding="utf-8") if args.sha256sums
                   else fetch(RELEASE_URL.format(repo=REPO, pub=pub, name="SHA256SUMS")))
    leeme_text = (args.leeme.read_text(encoding="utf-8") if args.leeme
                  else fetch(RELEASE_URL.format(repo=REPO, pub=pub, name="LEEME-ARTEFACTOS.md")))
    hashes = parse_sha256sums(hashes_text)
    sizes = parse_leeme_sizes(leeme_text)
    if not hashes or not sizes:
        print("[FAIL] generate_web: SHA256SUMS o LEEME-ARTEFACTOS.md sin datos de la release", flush=True)
        return 1

    missing = sorted(k.replace("{version}", pub) for k in artifact_keys(args.web_dir)
                     if k.replace("{version}", pub) not in hashes)
    if missing:
        print(f"[FAIL] generate_web: artefactos sin hash en SHA256SUMS: {missing}", flush=True)
        return 1

    tokens = {name: cache_token(args.web_dir / name) for name in ("styles.css", "app.js")}
    ctx = {
        "published": pub,
        "development": dev_version(ROOT, state),
        "certification": state["certification"],
        "hashes": hashes,
        "sizes": sizes,
        "tokens": tokens,
    }
    changed = 0
    for html in sorted(args.web_dir.rglob("*.html")):
        original = html.read_text(encoding="utf-8")
        rendered = render(original, ctx)
        if rendered != original:
            html.write_text(rendered, encoding="utf-8")
            changed += 1
    print(f"[PASS] generate_web: v{pub}, dev {ctx['development']}, "
          f"cert {cert_total(ctx)}/{ctx['certification']['failures']}, "
          f"{len(hashes)} hashes, {len(sizes)} tamaños, {changed} HTML actualizados", flush=True)
    return 0


def cert_total(ctx: dict) -> int:
    return int(ctx["certification"]["total"])


if __name__ == "__main__":
    raise SystemExit(main())
