#!/usr/bin/env python3
"""Orden del código (T-260, RFC-0026): nombres en inglés y ficheros pequeños.

Dos comprobaciones sobre el código propio (`kernel/`, `boot/`, `userland/`, `modules/`, `scripts/` y
`.github/workflows/`; ficheros `.rs`, `.py`, `.asm`, `.inc`, `.S`, `.c`, `.h`, `.cpp`, `.java`, `.sh` y
`.yml`; de los flujos, solo los nombres: ver `workflow_names`). `legacy/` y las evidencias de `docs/` quedan
fuera: son históricas.

- **Nombres.** Ningún identificador nuevo en español. Se mira el código sin comentarios ni cadenas:
  los comentarios, la documentación y los textos de pantalla siguen en español (regla 12 de
  RFC-0024). Un identificador está en español si una de sus palabras (`snake_case` y `CamelCase`
  partidos) está en el léxico (`scripts/spanish_words.txt` más los términos del glosario,
  `docs/GLOSARIO_CODIGO.md`) o lleva tilde o eñe. Lo que ya había queda congelado por fichero en
  `scripts/names_debt.txt`. Falla un identificador en español que no está congelado en ningún
  fichero, sea de una línea nueva o de un fichero nuevo. Usar uno congelado en otro fichero vale:
  llamar a una función de una zona que aún no se ha renombrado no es inventar un nombre.
- **Tamaño.** Ningún fichero pasa de 800 líneas. Los que ya pasaban están en
  `scripts/size_debt.txt` con su tamaño, y no pueden crecer.
- **Nombres de fichero (T-280).** Ni el fichero ni sus directorios (sin contar la zona ni la extensión)
  llevan palabras en español, con el mismo léxico. Los que ya las llevaban están en
  `scripts/file_name_debt.txt` y salen cuando su zona los renombra; uno nuevo, o uno renombrado a otro
  nombre en español, falla.

Las dos deudas solo bajan. Cuando una zona se reordena (T-261 … T-272), sus entradas salen con
`--update-debt`, que quita lo que ya no está y baja los tamaños, pero nunca añade nada.

Uso:
  python3 scripts/code_order.py                      comprueba (lo ejecuta check_repo.py)
  python3 scripts/code_order.py --update-debt   quita de las deudas lo que ya se arregló
  python3 scripts/code_order.py --freeze           rehace las deudas desde cero (solo T-260 o con
                                                     una decisión del usuario apuntada en RFC-0026)
  python3 scripts/code_order.py --file RUTA       lista los identificadores en español de RUTA
"""
from __future__ import annotations

import io
import keyword
import re
import subprocess
import sys
import tokenize
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ZONES = ("kernel", "boot", "userland", "modules", "scripts", ".github/workflows")
EXTENSIONS = (".rs", ".py", ".asm", ".inc", ".S", ".c", ".h", ".cpp", ".java", ".sh", ".yml")
SKIPPED_DIRS = {"target", "build", "__pycache__", ".git", "legacy", "node_modules", ".venv"}
MAX_LINES = 800

LEXICON_FILE = "scripts/spanish_words.txt"
GLOSSARY_FILE = "docs/GLOSARIO_CODIGO.md"
NAMES_DEBT_FILE = "scripts/names_debt.txt"
SIZE_DEBT_FILE = "scripts/size_debt.txt"
FILE_NAMES_DEBT_FILE = "scripts/file_name_debt.txt"
# Palabras de nombres de fichero que el léxico no trae (compuestas o poco frecuentes). No van al léxico
# porque también están en identificadores congelados con otra forma.
FILE_NAME_WORDS = {"autocomprobacion", "forensia", "prerequisitos", "reintentos", "topologias"}

# T-267: no empieza detrás de una cifra, para que `0x2de92c6f` o `1u32` no cuenten como nombres.
IDENTIFIER = re.compile(r"(?<!\w)[^\W\d]\w*", re.UNICODE)

RUST_KEYWORDS = set("""as async await break const continue crate dyn else enum extern false fn for if impl in
let loop match mod move mut pub ref return self Self static struct super trait true type union unsafe use
where while abstract become box do final macro override priv try typeof unsized virtual yield""".split())
C_KEYWORDS = set("""auto break case char const continue default do double else enum extern float for goto if
inline int long register restrict return short signed sizeof static struct switch typedef union unsigned
void volatile while""".split())


# ── Quitar comentarios y cadenas, sin mover las líneas ─────────────────────────────────────────

def _blank(text: str) -> str:
    """El mismo texto con todo cambiado por espacios menos los saltos de línea."""
    return re.sub(r"[^\n]", " ", text)


_RUST_SPECIAL = re.compile(r"""//|/\*|b?r#*"|b?"|b?'""")
_RUST_RAW_OPEN = re.compile(r'b?r(#*)"')
_RUST_CHAR = re.compile(r"""b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'""")
_RUST_STRING_END = re.compile(r'(?:\\.|[^"\\])*"', re.S)
_NESTED_COMMENT = re.compile(r"/\*|\*/")


def strip_rust(source: str) -> str:
    """Código Rust sin comentarios (también anidados), cadenas, cadenas crudas ni caracteres. Las
    vidas (`'a`) se quitan también: no son nombres propios del código."""
    out: list[str] = []
    i, n = 0, len(source)
    while i < n:
        m = _RUST_SPECIAL.search(source, i)
        if not m:
            out.append(source[i:])
            break
        start, token = m.start(), m.group(0)
        if token[0] in "rb" and _ident_before(source, start):
            out.append(source[i:m.end() - 1])  # `xr"…"` no es una cadena cruda: sigue desde la comilla
            i = m.end() - 1
            continue
        out.append(source[i:start])
        if token == "//":
            end = source.find("\n", start)
            end = n if end < 0 else end
        elif token == "/*":
            depth, j = 1, start + 2
            while depth:
                c = _NESTED_COMMENT.search(source, j)
                if not c:
                    j = n
                    break
                depth += 1 if c.group(0) == "/*" else -1
                j = c.end()
            end = j
        elif "r" in token:
            hashes = _RUST_RAW_OPEN.match(token).group(1)
            close = source.find('"' + hashes, m.end())
            end = n if close < 0 else close + 1 + len(hashes)
        elif token.endswith('"'):
            s = _RUST_STRING_END.match(source, m.end())
            end = s.end() if s else n
        else:
            c = _RUST_CHAR.match(source, start)
            if c:
                end = c.end()
            else:  # una vida: se quita con su nombre
                life = IDENTIFIER.match(source, m.end())
                end = life.end() if life else m.end()
        out.append(_blank(source[start:end]))
        i = end
    return "".join(out)


def _ident_before(source: str, i: int) -> bool:
    return i > 0 and (source[i - 1].isalnum() or source[i - 1] == "_")


def strip_c(source: str) -> str:
    """Código C sin comentarios, cadenas ni caracteres."""
    pattern = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
    return pattern.sub(lambda m: _blank(m.group(0)), source)


def strip_asm(source: str) -> str:
    """NASM sin comentarios (`;`) ni cadenas."""
    pattern = re.compile(r'"[^"\n]*"|\'[^\'\n]*\'|`(?:\\.|[^`\\\n])*`|;[^\n]*')
    return pattern.sub(lambda m: _blank(m.group(0)), source)


def strip_gas(source: str) -> str:
    """Ensamblador GNU (`.S`, pasa por el preprocesador de C): sin comentarios `/* */`, `//`, `#` al
    principio de línea que no sea directiva del preprocesador, ni cadenas."""
    source = strip_c(source)
    return re.sub(r"(?m)^\s*#(?!\s*(?:include|define|if|ifdef|ifndef|else|elif|endif|undef)\b)[^\n]*",
                  lambda m: _blank(m.group(0)), source)


_SHELL_DEFINITIONS = re.compile(
    r"(?m)^\s*(?:function\s+)?([A-Za-z_]\w*)\s*\(\s*\)"                    # nombre() {
    r"|^\s*function\s+([A-Za-z_]\w*)"                                         # function nombre
    r"|(?:^\s*|[;&|({]\s*|\b(?:then|do|else|local|export|readonly|declare(?:\s+-\w+)*)\s+)"
    r"([A-Za-z_]\w*)(?=\+?=)"                                                 # T-285: también sangradas
    r"|\bfor\s+([A-Za-z_]\w*)\s+in\b"
    r"|\bread\s+(?:-\w+\s+)*((?:[A-Za-z_]\w*\s*)+)")


def shell_names(source: str) -> list[tuple[int, str]]:
    """Nombres que define un guion de shell: funciones, variables asignadas, `local`, `export`, los de
    `for … in` y `read`. Las palabras sueltas de las órdenes son argumentos, no nombres."""
    code = re.sub(r"(?m)(^|\s)#[^\n]*", lambda m: m.group(1) + _blank(m.group(0)[len(m.group(1)):]), source)
    code = re.sub(r"'[^']*'", lambda m: _blank(m.group(0)), code)
    names = []
    for m in _SHELL_DEFINITIONS.finditer(code):
        line = code.count("\n", 0, m.start()) + 1
        for group in m.groups():
            if group:
                names.extend((line, name) for name in group.split())
    return names


def python_names(source: str) -> list[tuple[int, str]]:
    """Los nombres de un fichero de Python (tokenize), sin palabras clave."""
    names = []
    try:
        for tok in tokenize.generate_tokens(io.StringIO(source).readline):
            if tok.type == tokenize.NAME and not keyword.iskeyword(tok.string) \
                    and not keyword.issoftkeyword(tok.string):
                names.append((tok.start[0], tok.string))
    except (tokenize.TokenError, IndentationError, SyntaxError):
        return _regex_names(re.sub(r"#[^\n]*", "", source), set())
    return names


# T-285: los flujos de la CI. Cuentan los nombres que define el flujo: los ids de los trabajos y de los
# pasos, las claves de `env:`, `matrix:`, `outputs:` e `inputs:`, las salidas que escribe un paso
# (`echo "nombre=…" >> "$GITHUB_OUTPUT"`), las variables de shell de los `run:` y el Python de sus
# heredocs. Las claves propias de GitHub (`runs-on`, `steps`…) y los textos (`name:`) no cuentan.
_YAML_KEY = re.compile(r"^( *)(?:- )?([A-Za-z_][\w-]*):(?:\s|$)")
_NAMED_BLOCKS = {"env", "matrix", "outputs", "inputs"}
_EXPRESSION = re.compile(r"\$\{\{(.*?)\}\}")
_EXPRESSION_NAMES = re.compile(r"\b(?:steps|needs)\.([\w-]+)(?:\.outputs\.([\w-]+))?"
                               r"|\b(?:matrix|env|inputs)\.([\w-]+)")
_STEP_OUTPUT = re.compile(r"""\becho\s+["']?([A-Za-z_][\w-]*)=.*>>\s*["']?\$\{?GITHUB_(?:OUTPUT|ENV)""")
_HEREDOC = re.compile(r"""\bpython3?\b[^\n]*<<-?\s*['"]?(\w+)['"]?""")


def _yaml_name(name: str) -> str:
    return name.replace("-", "_")


def _run_names(lines: list[str], first: int) -> list[tuple[int, str]]:
    """Los nombres de un bloque `run:` (líneas ya sin sangría; `first` es el número de su primera
    línea): el shell, el Python de los heredocs de `python3` y las salidas a `$GITHUB_OUTPUT`."""
    names: list[tuple[int, str]] = []
    shell = list(lines)
    i = 0
    while i < len(lines):
        m = _HEREDOC.search(lines[i])
        if m:
            end = next((j for j in range(i + 1, len(lines)) if lines[j].strip() == m.group(1)), len(lines))
            body = "\n".join(lines[i + 1:end])
            names += [(first + i + n, name) for n, name in python_names(body)]
            for j in range(i + 1, end):
                shell[j] = ""
            i = end
        i += 1
    for n, line in enumerate(shell):
        for m in _STEP_OUTPUT.finditer(line):
            names.append((first + n, _yaml_name(m.group(1))))
    code = _EXPRESSION.sub(lambda m: _blank(m.group(0)), "\n".join(shell))
    names += [(first + n - 1, name) for n, name in shell_names(code)]
    return names


def workflow_names(source: str) -> list[tuple[int, str]]:
    """(línea, nombre) de un flujo de GitHub Actions, sin leer YAML entero: basta la sangría."""
    lines = source.split("\n")
    names: list[tuple[int, str]] = []
    blocks: list[tuple[int, str]] = []  # (sangría, clave) de los antepasados de la línea
    i = 0
    while i < len(lines):
        raw = lines[i]
        number = i + 1
        for m in _EXPRESSION.finditer(raw):
            for g in _EXPRESSION_NAMES.finditer(m.group(1)):
                names += [(number, _yaml_name(x)) for x in g.groups() if x]
        stripped = raw.split(" #", 1)[0] if not raw.lstrip().startswith("#") else ""
        m = _YAML_KEY.match(stripped)
        if not m:
            i += 1
            continue
        indent = len(m.group(1)) + (2 if stripped.lstrip().startswith("- ") else 0)
        key = m.group(2)
        while blocks and blocks[-1][0] >= indent:
            blocks.pop()
        parent = blocks[-1][1] if blocks else ""
        if parent in _NAMED_BLOCKS or (parent == "jobs" and indent == blocks[-1][0] + 2):
            names.append((number, _yaml_name(key)))
        value = stripped[m.end():].strip()
        if key == "id" and value:
            names.append((number, _yaml_name(value.strip("'\""))))
        if key == "run":
            if value[:1] in ("|", ">"):
                body, j = [], i + 1
                while j < len(lines) and (not lines[j].strip() or len(lines[j]) - len(lines[j].lstrip()) > indent):
                    body.append(lines[j])
                    j += 1
                pad = min((len(b) - len(b.lstrip()) for b in body if b.strip()), default=0)
                names += _run_names([b[pad:] for b in body], i + 2)
                i = j
                continue
            names += _run_names([value], number)
        blocks.append((indent, key))
        i += 1
    return names


def _regex_names(code: str, keywords: set[str]) -> list[tuple[int, str]]:
    names = []
    for number, line in enumerate(code.split("\n"), 1):
        for m in IDENTIFIER.finditer(line):
            if m.group(0) not in keywords:
                names.append((number, m.group(0)))
    return names


def identifiers(path: Path, source: str) -> list[tuple[int, str]]:
    """(línea, identificador) del código de `path`, sin comentarios ni cadenas."""
    suffix = path.suffix
    if suffix == ".py":
        return python_names(source)
    if suffix == ".rs":
        return _regex_names(strip_rust(source), RUST_KEYWORDS)
    if suffix in (".c", ".h", ".cpp", ".java"):  # T-271: C++ y Java tienen los mismos comentarios y cadenas que C
        return _regex_names(strip_c(source), C_KEYWORDS)
    if suffix in (".asm", ".inc"):  # .inc: trozos de NASM con %include (T-262)
        return _regex_names(strip_asm(source), set())
    if suffix == ".S":
        return _regex_names(strip_gas(source), C_KEYWORDS)
    if suffix == ".sh":
        return shell_names(source)
    if suffix == ".yml":
        return workflow_names(source)
    return []


# ── Léxico ─────────────────────────────────────────────────────────────────────────────────────

def words_of(identifier: str) -> list[str]:
    """Las palabras de un identificador, en minúsculas: `TablaDeProcesos2` → tabla, de, procesos;
    `HTTPServidor` → http, servidor; `señpending_alt` → señal, pendiente."""
    words = []
    for part in re.split(r"[\W_\d]+", identifier):
        start = 0
        for i in range(1, len(part)):
            prev, cur = part[i - 1], part[i]
            nxt = part[i + 1] if i + 1 < len(part) else ""
            if (prev.islower() and cur.isupper()) or (prev.isupper() and cur.isupper() and nxt.islower()):
                words.append(part[start:i])
                start = i
        if part[start:]:
            words.append(part[start:])
    return [w.lower() for w in words]


def has_spanish_letters(word: str) -> bool:
    return any(unicodedata.decomposition(ch) or ch in "ñÑ" for ch in word if not ch.isascii())


@dataclass
class Lexicon:
    spanish: set[str]
    allowed: set[str]
    allowed_identifiers: set[str] = field(default_factory=set)

    def spanish_words(self, identifier: str) -> list[str]:
        if identifier in self.allowed_identifiers:
            return []
        found = []
        for word in words_of(identifier):
            if word in self.allowed:
                continue
            if word in self.spanish or has_spanish_letters(word):
                found.append(word)
        return found

    def is_spanish(self, identifier: str) -> bool:
        return bool(self.spanish_words(identifier))


def glossary_terms(root: Path = ROOT) -> tuple[set[str], set[str], set[str]]:
    """Del glosario: las palabras en español de la tabla de términos, las palabras permitidas y los
    identificadores permitidos enteros.

    Términos: filas `| español | english | … |` de la sección «Términos». Permitidos: lo que va entre
    comillas invertidas en las secciones «Palabras permitidas» e «Identificadores permitidos»."""
    path = root / GLOSSARY_FILE
    spanish: set[str] = set()
    allowed: set[str] = set()
    identifiers_ok: set[str] = set()
    if not path.exists():
        return spanish, allowed, identifiers_ok
    section = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            section = line[3:].strip().lower()
            continue
        if section.startswith("términos") and line.startswith("|") and not re.match(r"\|\s*-", line):
            cells = [c.strip() for c in line.strip("|").split("|")]
            if len(cells) >= 2 and cells[0].lower() not in ("español", ""):
                for term in re.findall(r"[^\W\d_]+", cells[0].lower()):
                    if len(term) >= 3:
                        spanish.add(_fold(term))
        elif section.startswith("palabras permitidas"):
            allowed.update(w.lower() for w in re.findall(r"`([^\W\d_]+)`", line))
        elif section.startswith("identificadores permitidos"):
            identifiers_ok.update(re.findall(r"`([^\W\d]\w*)`", line))
    return spanish, allowed, identifiers_ok


def _fold(word: str) -> str:
    """Sin tildes (los identificadores ASCII escriben «funcion», no «función»)."""
    return "".join(ch for ch in unicodedata.normalize("NFD", word) if not unicodedata.combining(ch))


def load_lexicon(root: Path = ROOT) -> Lexicon:
    spanish: set[str] = set()
    path = root / LEXICON_FILE
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.split("#", 1)[0].strip()
            if line:
                spanish.add(line.lower())
    terms, allowed, identifiers_ok = glossary_terms(root)
    return Lexicon(spanish | terms, allowed, identifiers_ok)


# ── El árbol ───────────────────────────────────────────────────────────────────────────────────

def code_files(root: Path = ROOT) -> list[Path]:
    """Los ficheros de código de las zonas. En un repositorio de git, solo los seguidos: lo generado o
    sin añadir no cuenta (en la CI y en local se mira lo mismo)."""
    try:
        listed = subprocess.run(["git", "-C", str(root), "ls-files", "-z", "--", *ZONES],
                                capture_output=True, check=True, timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        listed = None
    if listed is not None and (root / ".git").exists():
        files = []
        for rel in listed.decode("utf-8", "replace").split("\0"):
            path = root / rel
            if rel and path.suffix in EXTENSIONS and not SKIPPED_DIRS.intersection(Path(rel).parts) \
                    and path.is_file():
                files.append(path)
        return sorted(files)
    files = []
    for zone in ZONES:
        base = root / zone
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if path.suffix in EXTENSIONS and path.is_file() \
                    and not SKIPPED_DIRS.intersection(path.relative_to(root).parts):
                files.append(path)
    return sorted(files)


def spanish_identifiers(path: Path, lexicon: Lexicon, source: str | None = None) -> dict[str, int]:
    """Identificador en español → primera línea donde aparece."""
    if source is None:
        source = path.read_text(encoding="utf-8", errors="replace")
    found: dict[str, int] = {}
    for line, name in identifiers(path, source):
        if name not in found and lexicon.is_spanish(name):
            found[name] = line
    return found


def spanish_path_words(rel: str, lexicon: Lexicon) -> list[str]:
    """Palabras en español del nombre de un fichero y de sus directorios, sin la zona ni la extensión."""
    found: list[str] = []
    for part in rel.split("/")[1:]:
        stem = part.split(".", 1)[0].replace("-", "_")
        words = lexicon.spanish_words(stem) + [w for w in words_of(stem) if w.lower() in FILE_NAME_WORDS]
        found += [w.lower() for w in words if w.lower() not in found]
    return found


def line_count(path: Path) -> int:
    with path.open("rb") as f:
        return sum(1 for _ in f)


# ── Deudas ─────────────────────────────────────────────────────────────────────────────────────

DEBT_HEADER_NAMES = """# Deuda congelada de nombres en español (T-260, RFC-0026). Una línea por fichero:
# «ruta: identificador identificador …». Solo baja: un identificador en español que no esté en
# ninguna línea hace fallar scripts/code_order.py. Cuando una zona se renombra, sus nombres salen
# con --update-debt. No se edita a mano para añadir.
"""
DEBT_HEADER_SIZE = """# Deuda congelada de tamaño (T-260, RFC-0026): ficheros de más de 800 líneas, con las que
# tenían al congelarse. No pueden crecer; salen de aquí cuando su zona se reordena
# (scripts/code_order.py --update-debt).
"""
DEBT_HEADER_FILES = """# Deuda congelada de nombres de fichero en español (T-280, RFC-0026). Una línea por fichero:
# «ruta: palabras». Solo baja: un fichero nuevo, o renombrado, con una palabra en español en su nombre o
# en el de sus directorios hace fallar scripts/code_order.py. Salen con --update-debt cuando su zona
# los renombra (T-266, T-269 … T-272, T-281). No se edita a mano para añadir.
"""


def read_file_names_debt(root: Path = ROOT) -> dict[str, list[str]]:
    debt: dict[str, list[str]] = {}
    path = root / FILE_NAMES_DEBT_FILE
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or ":" not in line:
                continue
            rel, words = line.split(":", 1)
            debt[rel.strip()] = words.split()
    return debt


def write_file_names_debt(debt: dict[str, list[str]], root: Path = ROOT) -> None:
    lines = [f"{rel}: {' '.join(words)}" for rel, words in sorted(debt.items())]
    (root / FILE_NAMES_DEBT_FILE).write_text(DEBT_HEADER_FILES + "\n".join(lines) + "\n", encoding="utf-8")


def read_names_debt(root: Path = ROOT) -> dict[str, set[str]]:
    debt: dict[str, set[str]] = {}
    path = root / NAMES_DEBT_FILE
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or ": " not in line:
                continue
            rel, names = line.split(": ", 1)
            debt[rel] = set(names.split())
    return debt


def read_size_debt(root: Path = ROOT) -> dict[str, int]:
    debt: dict[str, int] = {}
    path = root / SIZE_DEBT_FILE
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or not line.strip():
                continue
            count, rel = line.split(None, 1)
            debt[rel.strip()] = int(count)
    return debt


def write_names_debt(debt: dict[str, set[str]], root: Path = ROOT) -> None:
    lines = [f"{rel}: {' '.join(sorted(names))}" for rel, names in sorted(debt.items()) if names]
    (root / NAMES_DEBT_FILE).write_text(DEBT_HEADER_NAMES + "\n".join(lines) + "\n", encoding="utf-8")


def write_size_debt(debt: dict[str, int], root: Path = ROOT) -> None:
    lines = [f"{count} {rel}" for rel, count in sorted(debt.items(), key=lambda kv: (-kv[1], kv[0]))]
    (root / SIZE_DEBT_FILE).write_text(DEBT_HEADER_SIZE + "\n".join(lines) + "\n", encoding="utf-8")


@dataclass
class Scan:
    names: dict[str, dict[str, int]]   # ruta → {identificador en español: línea}
    sizes: dict[str, int]              # ruta → líneas
    paths: dict[str, list[str]] = field(default_factory=dict)  # ruta → palabras en español de su nombre
    markers: dict[str, dict[str, int]] = field(default_factory=dict)  # ruta → {rótulo o clave en español: línea}


# ── Lo que lee una máquina: rótulos entre corchetes, marcadores y claves (T-289, RFC-0026) ──────

MARKER_TAG = re.compile(r"\[([A-Z][A-Z0-9_]*(?:-[A-Z0-9_]+)+)\]")
MARKER_RUN = re.compile(r"(?<![A-Za-z0-9_])([A-Z][A-Z0-9_]*(?:-[A-Z0-9_]+)+)(?![a-z0-9_])")
MARKER_SPACE_TAG = re.compile(r"\[([A-Z][A-Z ]*[A-Z])\]")
MARKER_KEY = re.compile(r'"([a-z0-9]+(?:_[a-z0-9]+)+)"')
MARKER_BARE_KEY = re.compile(r"(?<![A-Za-z0-9_])([a-z][a-z0-9]*(?:_[a-z0-9]+)+)(?![A-Za-z0-9_])")
MARKER_ARTIFACT = re.compile(r"(?<![A-Za-z0-9_-])(portix-os-[a-z0-9]+(?:-[a-z0-9]+)*)")
MARKER_COMMENT = re.compile(r"^\s*(//|#|\*|/\*|--|;)")
MARKER_INLINE_COMMENT = re.compile(r"\s(?://|#)\s")
MARKER_USAGE = re.compile(r"^\s*(Uso|Usage):")
# Texto de pantalla para personas (la política lo deja en español), no rótulos de máquina.
MARKER_KEEP = {"MODIFICADO", "ASISTENTE", "ADVERTENCIA", "PELIGRO", "AVISO", "CIERRE", "ETIQUETA"}
# Nombres estándar (no son español) y nombres de evidencia histórica que no se tocan.
MARKER_ALLOWED = {"FIN-WAIT-2", "serie_suite113"}
# Nombres estándar de C/Linux (POSIX, signalfd, TCP): no son español.
MARKER_ALLOWED |= {f"sin_{w}" for w in ("addr","family","zero","port")} | {f"sin6_{w}" for w in ("addr","family","flowinfo","port","scope_id")} \
    | {f"ssi_{w}" for w in ("signo","errno","code","pid","uid","fd","tid","band","overrun","trapno","status","int","ptr","addr","addr_lsb","addr_lo","addr_hi","arch","call","line","timerid","sys")}
MARKER_ALLOWED |= {"snd_una","snd_nxt","snd_wnd","snd_wscale"}
MARKER_ALLOWED |= {"si_signo", "si_errno", "si_code", "si_pid", "si_uid", "si_status", "si_addr", "si_band"}
# El Torito es el nombre de la norma de arranque ISO.
MARKER_ALLOWED |= {"read_el_torito", "test_patch_bit_writes_el_torito_table"}
# El activo de la release publicada se llama LEEME-ARTEFACTOS.md: es un nombre externo ya
# publicado que el generador web tiene que leer tal cual; al publicar la siguiente release
# con el nombre en inglés, esta entrada se retira.
MARKER_ALLOWED |= {"LEEME-ARTEFACTOS"}
# La prueba de T-288 cita los nombres viejos a propósito (falla si vuelven).
# Cita los nombres viejos a propósito (falla si vuelven) o traduce evidencia histórica.
MARKER_SKIP = {"scripts/test_t288_abi_names_host.py", "scripts/test_code_order.py",
               "scripts/test_checks_b203.py"}


def spanish_markers(path: Path, lexicon: "Lexicon", source: str | None = None,
                    identifiers: set[str] | None = None) -> dict[str, int]:
    """Rótulo, marcador o clave leído por una máquina con palabras en español → primera línea.

    Rótulos de la serie entre corchetes (`[SILICON-PASS]`), marcadores sin corchete
    (`T-SPAWN-END`), claves snake_case entre comillas (`ext2_write_cycles`), la marca de los
    commits (`[full suite]`) y los nombres de artefacto de la CI. No mira comentarios (el
    texto para personas sigue en español), las líneas `Uso:`/`Usage:` ni los marcadores de
    pantalla de MARKER_KEEP."""
    if source is None:
        source = path.read_text(encoding="utf-8", errors="replace")
    found: dict[str, int] = {}

    def spanish(token: str, sep: str) -> bool:
        return any(lexicon.spanish_words(w) for w in token.split(sep))

    for number, line in enumerate(source.split("\n"), 1):
        if MARKER_USAGE.match(line) or MARKER_COMMENT.match(line) or "Uso: " in line or "Usage: " in line:
            continue
        code = MARKER_INLINE_COMMENT.split(line, 1)[0]
        for m in MARKER_TAG.finditer(code):
            tag = m.group(1)
            if tag not in MARKER_KEEP and tag not in MARKER_ALLOWED and spanish(tag, "-"):
                found.setdefault(f"[{tag}]", number)
        for m in MARKER_SPACE_TAG.finditer(code):
            tag = m.group(1)
            if tag not in MARKER_KEEP and spanish(tag, " "):
                found.setdefault(f"[{tag}]", number)
        for m in MARKER_RUN.finditer(code):
            run = m.group(1)
            if run in MARKER_ALLOWED:
                continue
            if f"[{run}]" not in found and spanish(run, "-"):
                found.setdefault(run, number)
        for m in MARKER_KEY.finditer(code):
            key = m.group(1)
            if key in MARKER_ALLOWED:
                continue
            if any(len(w) > 2 and lexicon.spanish_words(w) for w in key.split("_")):
                found.setdefault(key, number)
        for m in MARKER_BARE_KEY.finditer(code):
            key = m.group(1)
            if key in MARKER_ALLOWED or identifiers and key in identifiers:
                continue
            if any(len(w) > 2 and lexicon.spanish_words(w) for w in key.split("_")):
                found.setdefault(key, number)
        for m in MARKER_ARTIFACT.finditer(code):
            name = m.group(1)
            if spanish(name.removeprefix("portix-os-"), "-"):
                found.setdefault(name, number)
        if "[" + "suite completa]" in code:
            found.setdefault("[" + "suite completa]", number)
    return found


def scan(root: Path = ROOT, lexicon: Lexicon | None = None) -> Scan:
    lexicon = lexicon or load_lexicon(root)
    names, sizes, paths, markers = {}, {}, {}, {}
    for path in code_files(root):
        rel = path.relative_to(root).as_posix()
        found = spanish_identifiers(path, lexicon)
        if found:
            names[rel] = found
        sizes[rel] = line_count(path)
        words = spanish_path_words(rel, lexicon)
        if words:
            paths[rel] = words
        if rel in MARKER_SKIP:
            continue
        # Los identificadores declarados no son rótulos: los mira la regla de nombres.
        found_m = spanish_markers(path, lexicon, identifiers=set(names.get(rel, {})))
        if found_m:
            markers[rel] = found_m
    return Scan(names, sizes, paths, markers)


def problems(result: Scan, names_debt: dict[str, set[str]], size_debt: dict[str, int],
             file_debt: dict[str, list[str]] | None = None) -> list[str]:
    """Lo que hace fallar la comprobación; vacío si todo está en orden. Sin `file_debt` no se miran los
    nombres de fichero."""
    failures = []
    # Un nombre congelado vale en cualquier fichero: una línea nueva puede llamar a una función en
    # español de otra zona que aún no se ha renombrado. Lo que falla es un nombre en español nuevo.
    frozen = set().union(*names_debt.values()) if names_debt else set()
    for rel, found in sorted(result.names.items()):
        for name, line in sorted(found.items(), key=lambda kv: kv[1]):
            if name not in frozen:
                failures.append(f"{rel}:{line}: identificador en español `{name}`; usa el inglés del glosario "
                                f"({GLOSSARY_FILE})")
    for rel, count in sorted(result.sizes.items()):
        limit = size_debt.get(rel)
        if limit is None and count > MAX_LINES:
            failures.append(f"{rel}: {count} líneas; el tope es {MAX_LINES} (parte el fichero por responsabilidad)")
        elif limit is not None and count > limit:
            failures.append(f"{rel}: {count} líneas; estaba congelado en {limit} ({SIZE_DEBT_FILE}) y no puede crecer")
    if file_debt is not None:
        for rel, words in sorted(result.paths.items()):
            if rel not in file_debt:
                failures.append(f"{rel}: nombre de fichero en español ({', '.join(words)}); ponle el nombre en "
                                f"inglés del glosario ({GLOSSARY_FILE})")
    for rel, found in sorted(result.markers.items()):
        for name, line in sorted(found.items(), key=lambda kv: kv[1]):
            failures.append(f"{rel}:{line}: rótulo, marcador o clave leído por una máquina en español "
                            f"`{name}`; usa el inglés (T-289)")
    return failures


def stale_debt(result: Scan, names_debt: dict[str, set[str]], size_debt: dict[str, int]) -> int:
    """Entradas de las deudas que ya no hacen falta (lo que quitaría --update-debt)."""
    stale = 0
    for rel, names in names_debt.items():
        stale += len(names - set(result.names.get(rel, {})))
    for rel, limit in size_debt.items():
        count = result.sizes.get(rel)
        if count is None or count <= MAX_LINES or count < limit:
            stale += 1
    return stale


def reduced_debt(result: Scan, names_debt: dict[str, set[str]], size_debt: dict[str, int]):
    """Las deudas sin lo que ya se arregló. Nunca añade: lo nuevo sigue fallando.

    Un nombre congelado que se fue de su fichero a otro (código partido o movido, T-261) sigue al
    código: pasa a los ficheros donde está ahora. El conjunto de nombres congelados solo baja cuando
    un nombre desaparece del árbol.
    """
    names = {rel: names & set(result.names.get(rel, {})) for rel, names in names_debt.items()}
    frozen = set().union(*names_debt.values()) if names_debt else set()
    kept = set().union(*names.values()) if names else set()
    for rel, found in result.names.items():
        moved = (set(found) & frozen) - kept
        if moved:
            names.setdefault(rel, set()).update(moved)
    sizes = {}
    for rel, limit in size_debt.items():
        count = result.sizes.get(rel)
        if count is not None and count > MAX_LINES:
            sizes[rel] = min(limit, count)
    return names, sizes


def frozen_debt(result: Scan):
    names = {rel: set(found) for rel, found in result.names.items()}
    sizes = {rel: count for rel, count in result.sizes.items() if count > MAX_LINES}
    return names, sizes


def main(argv: list[str]) -> int:
    if argv[:1] == ["--file"] and len(argv) == 2:
        path = (ROOT / argv[1]).resolve()
        for name, line in sorted(spanish_identifiers(path, load_lexicon()).items(), key=lambda kv: kv[1]):
            print(f"{line}: {name}")
        return 0
    result = scan()
    names_debt, size_debt, file_debt = read_names_debt(), read_size_debt(), read_file_names_debt()
    if argv == ["--freeze"]:
        names, sizes = frozen_debt(result)
        write_names_debt(names)
        write_size_debt(sizes)
        write_file_names_debt(result.paths)
        print(f"[INFO] deuda congelada: {sum(map(len, names.values()))} identificadores en {len(names)} ficheros, "
              f"{len(sizes)} ficheros de más de {MAX_LINES} líneas")
        return 0
    if argv == ["--update-debt"]:
        names, sizes = reduced_debt(result, names_debt, size_debt)
        before = sum(map(len, names_debt.values())), len(size_debt)
        write_names_debt(names)
        write_size_debt(sizes)
        names_debt, size_debt = names, sizes
        files = {rel: words for rel, words in file_debt.items() if rel in result.paths}
        write_file_names_debt(files)
        print(f"[INFO] nombres de fichero: {len(file_debt)} → {len(files)}")
        file_debt = files
        print(f"[INFO] deuda de nombres: {before[0]} → {sum(map(len, names.values()))}; "
              f"deuda de tamaño: {before[1]} → {len(sizes)} ficheros")
        argv = []
    if argv:
        print(__doc__)
        return 2
    failures = problems(result, names_debt, size_debt, file_debt)
    for failure in failures:
        print(f"[FAIL] {failure}")
    if failures:
        return 1
    stale = stale_debt(result, names_debt, size_debt) + sum(1 for rel in file_debt if rel not in result.paths)
    note = f"; {stale} entradas ya arregladas (quítalas con --update-debt)" if stale else ""
    print(f"[PASS] Orden del código: ningún nombre nuevo en español ni fichero de más de {MAX_LINES} líneas "
          f"fuera de la deuda (nombres: {sum(map(len, names_debt.values()))} en {len(names_debt)} ficheros; "
          f"tamaño: {len(size_debt)} ficheros; nombres de fichero en español: {len(file_debt)}; "
          f"rótulos, marcadores y claves leídos por una máquina en español: "
          f"{sum(len(v) for v in result.markers.values())} en {len(result.markers)} ficheros){note}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
