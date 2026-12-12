#!/usr/bin/env python3
"""Comprueba que lo que dicen los `.md` vigentes cuadra con el plan (T-148, RFC-0011).

Los enlaces los vigila `verificar_enlaces.py` y las cifras `verificar_estado.py`. Esto mira el
**sentido** del texto:

1. **Tickets y RFC que existen.** Un `T-NNN` tiene que estar en `docs/plan/TICKETS.md` o en el
   archivo `docs/historico/TICKETS.md`; un `RFC-NNNN` tiene que existir en `docs/plan/rfc/`.
2. **Estados que cuadran.** «hecho(s) T-…» exige que esos tickets estén en «Hecho»; «falta(n)
   T-…», «pendiente(s) T-…», «se absorberá con T-…» o «queda(n) T-…» exige que **no** lo estén;
   «T-NNN (Listo)» y similares tienen que coincidir con `TICKETS.md`. Los rangos `T-050…T-055`
   se expanden.
3. **Documentos que existen.** Una ruta `algo.md` entre comillas invertidas tiene que existir.
   Si el documento está archivado en `docs/historico/`, la línea tiene que decirlo (origen,
   archivado, absorbido…): un archivado no puede citarse como si siguiera vigente.
4. **Citas `fichero:línea` que apuntan a algo** (T-193). `ruta.rs:120` o `ruta.rs:120-140` entre
   comillas invertidas tiene que nombrar un fichero que exista (desde la raíz, desde
   `kernel/src/` o junto al documento) y unas líneas dentro de su longitud. No detecta una línea
   que se haya movido, sí un fichero renombrado o borrado y una cita que se sale del fichero.

La columna «Origen» de `TICKETS.md` se salta: cuenta de dónde salió cada ticket.
"""
from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import verificar_estado  # noqa: E402

# Documentos que citan el pasado a propósito (registro, evidencia o generado).
EXCLUIDOS = {
    "CHANGELOG.md": "registro histórico",
    "docs/PRUEBAS_PENDIENTES_TEST_POSIX.md": "generado; historia de cada prueba",
    "docs/plan/AUDITORIA_DOCUMENTACION.md": "cita los documentos viejos como evidencia",
}
# Ficheros .md que no viven en el repositorio (los genera la CI o el usuario).
FUERA_DEL_REPO = {"LEEME-ARTEFACTOS.md"}

CONTEXTO_ARCHIVADO = re.compile(
    r"archiv|hist[óo]ric|origen|absorb|retirad|sustituye|antes del plan|aprobada en|aprobado|"
    r"viene de|fuente:|antigu|viej|se copia|T-052", re.I)
# Un fichero que ya no existe puede nombrarse si la línea lo dice.
CONTEXTO_BORRADO = re.compile(r"retirad|borrad|eliminad|ya no existe", re.I)
ID = r"T-\d{3}(?:\s*…\s*T-\d{3})?"
LISTA = rf"{ID}(?:(?:,\s*|\s+y\s+){ID})*"
AFIRMA_HECHO = re.compile(rf"\bhechos?:?\s+({LISTA})", re.I)
AFIRMA_ABIERTO = re.compile(
    rf"\b(?:faltan?|pendientes?|quedan?|se absorber[áa] con|por hacer:?)\s+({LISTA})", re.I)
ESTADO_ENTRE_PARENTESIS = re.compile(r"\b(T-\d{3})\s*\((hecho|listo|en espera|en curso|bloqueado)\)", re.I)
RUTA_MD = re.compile(r"`([\w./-]+\.md)`")
CITA_LINEA = re.compile(
    r"`((?:[\w.-]+/)*[\w.-]+\.(?:rs|py|asm|sh|c|h|S|ld|toml|json|yml|yaml)):(\d+)(?:-(\d+))?`")
# Desde dónde se resuelve una cita `fichero:línea` (además de la carpeta del documento).
BASES_CITA = (".", "kernel/src")


def comprobar_cita(raiz: Path, doc: Path, ruta: str, desde: int, hasta: int) -> str | None:
    """None si `ruta:desde-hasta` existe; si no, el motivo."""
    candidatos = [b / ruta for b in [raiz / x for x in BASES_CITA] + [doc.parent] if (b / ruta).is_file()]
    if not candidatos:
        return f"cita `{ruta}:{desde}` y `{ruta}` no existe (ni desde la raíz, ni desde kernel/src/, ni junto al documento)"
    lineas = len(candidatos[0].read_text(encoding="utf-8", errors="replace").splitlines())
    if desde < 1 or hasta < desde or hasta > lineas:
        rango = f"{desde}-{hasta}" if hasta != desde else str(desde)
        return f"cita `{ruta}:{rango}` y `{ruta}` tiene {lineas} líneas"
    return None


def expandir(lista: str) -> list[str]:
    ids = []
    for a, b in re.findall(r"T-(\d{3})(?:\s*…\s*T-(\d{3}))?", lista):
        ids += [f"T-{n:03d}" for n in range(int(a), int(b or a) + 1)]
    return ids


def cargar_plan(raiz: Path):
    tickets = {}
    for linea in (raiz / "docs/plan/TICKETS.md").read_text(encoding="utf-8").splitlines():
        if re.match(r"^\| T-\d{3} \|", linea):
            c = [x.strip() for x in linea.strip().strip("|").split(" | ")]
            tickets[c[0]] = c[4]
    hist = raiz / "docs/historico/TICKETS.md"
    viejos = set(re.findall(r"\bT-\d{3}\b", hist.read_text(encoding="utf-8"))) if hist.is_file() else set()
    rfcs = {m[1] for f in (raiz / "docs/plan/rfc").glob("RFC-*.md") if (m := re.match(r"RFC-(\d{4})", f.name))}
    archivados = {f.name for f in (raiz / "docs/historico").glob("*.md")}
    return tickets, viejos, rfcs, archivados


def sin_origen(rel: str, linea: str) -> str:
    """En TICKETS.md, la fila sin la última columna (Origen)."""
    if rel == "docs/plan/TICKETS.md" and re.match(r"^\| T-\d{3} \|", linea):
        return linea.rstrip().rstrip("|").rsplit(" | ", 1)[0]
    return linea


# Documentos de referencia que llevan la cabecera de estado (RFC-0011 §3, regla 2; T-140).
# Los generados (ABI_SYSCALLS, PRUEBAS_PENDIENTES_TEST_POSIX) dicen de dónde salen; readme,
# ROADMAP y CHANGELOG tienen sus propias comprobaciones (verificar_estado.py).
GENERADOS = {"ABI_SYSCALLS.md", "PRUEBAS_PENDIENTES_TEST_POSIX.md"}
CABECERA = re.compile(
    r"^> \*\*Estado:\*\* (vigente|histórico|propuesta) · \*\*Depende de:\*\* (.+?) · "
    r"\*\*Revisado:\*\* (?:`([0-9a-f]{7,40})`|pendiente \((T-\d{3})\))$")


def referencia(raiz: Path) -> list[Path]:
    fs = [p for p in sorted((raiz / "docs").glob("*.md")) if p.name not in GENERADOS]
    return fs + [raiz / n for n in ("QUICKSTART.md", "PREREQUISITES.md", "CONTRIBUTING.md")
                 if (raiz / n).is_file()]


def _git(raiz: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(raiz), *args], capture_output=True, text=True)


def commit_valido(raiz: Path, sha: str) -> str | None:
    """None si el commit existe y es antepasado de HEAD. En un clon superficial (la CI clona
    con fetch-depth 1) no hay historia que mirar: basta el formato."""
    if _git(raiz, "rev-parse", "--is-shallow-repository").stdout.strip() != "false":
        return None
    if _git(raiz, "cat-file", "-e", f"{sha}^{{commit}}").returncode != 0:
        return f"el commit `{sha}` no existe"
    if _git(raiz, "merge-base", "--is-ancestor", sha, "HEAD").returncode != 0:
        return f"el commit `{sha}` no es antepasado de HEAD"
    return None


def comprobar_cabeceras(raiz: Path, tickets: dict, rfcs: set) -> list[str]:
    errores = []
    for f in referencia(raiz):
        rel = f.relative_to(raiz).as_posix()
        primeras = f.read_text(encoding="utf-8").splitlines()[:6]
        m = next((m for m in map(CABECERA.match, primeras) if m), None)
        if not m:
            errores.append(f"{rel}: falta la cabecera «> **Estado:** … · **Depende de:** … · "
                           "**Revisado:** `commit` | pendiente (T-NNN)» en las primeras líneas")
            continue
        _, dep, sha, pendiente = m.groups()
        citadas = re.findall(r"RFC-(\d{4})", dep)
        if dep != "—" and not citadas:
            errores.append(f"{rel}: «Depende de» debe citar al menos una RFC o decir «—»")
        if sha and (e := commit_valido(raiz, sha)):
            errores.append(f"{rel}: {e}")
        if pendiente:
            if pendiente not in tickets:
                pass  # el chequeo general ya avisa de un ticket que no existe
            elif tickets[pendiente] == "Hecho":
                errores.append(f"{rel}: sigue «Revisado: pendiente ({pendiente})» y {pendiente} está «Hecho»")
    return errores


def comprobar(raiz: Path = RAIZ) -> list[str]:
    tickets, viejos, rfcs, archivados = cargar_plan(raiz)
    errores = comprobar_cabeceras(raiz, tickets, rfcs)
    for f in verificar_estado.vigentes(raiz):
        rel = f.relative_to(raiz).as_posix()
        if rel in EXCLUIDOS:
            continue
        dentro_de_codigo = False
        for i, linea in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            if linea.lstrip().startswith("```"):
                dentro_de_codigo = not dentro_de_codigo
                continue
            if dentro_de_codigo:
                continue
            texto = sin_origen(rel, linea)
            donde = f"{rel}:{i}"
            for t in re.findall(r"\bT-\d{3}\b", texto):
                if t not in tickets and t not in viejos:
                    errores.append(f"{donde}: {t} no existe ni en el plan ni en el archivo")
            for r in re.findall(r"\bRFC-(\d{4})\b", texto):
                if r not in rfcs:
                    errores.append(f"{donde}: RFC-{r} no existe")
            for m in AFIRMA_HECHO.finditer(texto):
                for t in expandir(m[1]):
                    if t in tickets and tickets[t] != "Hecho":
                        errores.append(f"{donde}: dice que {t} está hecho y en TICKETS.md está «{tickets[t]}»")
            for m in AFIRMA_ABIERTO.finditer(texto):
                for t in expandir(m[1]):
                    if tickets.get(t) == "Hecho":
                        errores.append(f"{donde}: da {t} por pendiente y en TICKETS.md está «Hecho»")
            for t, estado in ESTADO_ENTRE_PARENTESIS.findall(texto):
                if t in tickets and tickets[t].lower() != estado.lower():
                    errores.append(f"{donde}: {t} ({estado}) y en TICKETS.md está «{tickets[t]}»")
            for m in CITA_LINEA.finditer(texto):
                if e := comprobar_cita(raiz, f, m[1], int(m[2]), int(m[3] or m[2])):
                    errores.append(f"{donde}: {e}")
            contexto = re.sub(r"`[^`]*`|\]\([^)]*\)", "", texto)  # sin rutas: «VIEJO.md» no es contexto
            for ruta in RUTA_MD.findall(texto):
                nombre = ruta.rsplit("/", 1)[-1]
                if nombre in FUERA_DEL_REPO or "historico/" in ruta:
                    continue
                if any((base / ruta).exists() for base in (raiz, f.parent, raiz / "docs", raiz / "docs/plan")):
                    continue
                if nombre in archivados:
                    if not CONTEXTO_ARCHIVADO.search(contexto):
                        errores.append(f"{donde}: cita `{ruta}` como vigente y está archivado en docs/historico/")
                elif not CONTEXTO_BORRADO.search(contexto):
                    errores.append(f"{donde}: `{ruta}` no existe")
    return errores


def main() -> int:
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        print(f"[FAIL] {len(errores)} incoherencias entre los documentos vigentes y el plan")
        return 1
    print("[PASS] Documentos vigentes coherentes con el plan (tickets, RFC, estados y documentos citados)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
