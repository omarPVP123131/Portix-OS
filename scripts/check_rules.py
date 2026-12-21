#!/usr/bin/env python3
"""Reglas de código de RFC-0024 que se pueden comprobar sin compilar.

Regla 8, cero avisos: el núcleo (T-096) y el cargador UEFI (T-218) compilan con
`#![deny(warnings)]`, así que un aviso nuevo rompe el build. Este guion falla si, en cada uno:

  - su `main.rs` no lleva `#![deny(warnings)]` entre sus atributos de crate;
  - algún fichero de su `src` vuelve a permitir todos los avisos (`allow(warnings)`,
    `#![warn(warnings)]`), lo que anularía la regla sin que el build lo diga.

Los `allow` de un aviso concreto (`allow(dead_code)`) siguen valiendo: nombran lo que
permiten y quedan a la vista.

Regla 7, `// SAFETY:` en lo nuevo y en lo que se toque (T-214; la deuda, T-215). En `kernel/src`:

  - cada bloque `unsafe { … }` y cada `unsafe impl` sin `// SAFETY:` encima tiene que estar en la
    lista de deuda (`scripts/safety_debt.txt`). Un bloque se identifica por el hash de su texto:
    uno nuevo, o uno de la lista al que se le cambia algo, ya no está en ella y falla;
  - la lista solo baja: si tiene entradas que ya no son deuda (documentadas o borradas), falla
    hasta que se quitan con `--update-debt`, que nunca añade;
  - `clippy::undocumented_unsafe_blocks` está en `deny` exactamente en los módulos sin deuda
    (el módulo y sus submódulos): la CI pasa clippy con ese lint (`scripts/clippy_safety.py`).

Uso: python3 scripts/check_rules.py [--update-debt]
"""
from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import safety_rust  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
KERNEL = Path("kernel/src")
MAIN = KERNEL / "main.rs"
LOADER = Path("boot/efi/src")
# (directorio de fuentes, ticket que puso la regla)
CRATES = ((KERNEL, "T-096"), (LOADER, "T-218"))
DEBT = Path("scripts/safety_debt.txt")

_DENY = re.compile(r"^#!\[deny\(([^)]*)\)\]")
_CANCELS = re.compile(r"#!?\[(?:allow|warn|expect)\(([^)]*)\)\]")


def _without_comments(line: str) -> str:
    i = line.find("//")
    return line if i < 0 else line[:i]


def crate_attributes(text: str) -> list[str]:
    """Las líneas `#![...]` del principio del fichero (las de crate), sin comentarios."""
    attributes = []
    for line in text.splitlines():
        s = _without_comments(line).strip()
        if not s:
            continue
        if s.startswith("#!["):
            attributes.append(s)
            continue
        break
    return attributes


def check_warnings(root: Path) -> list[str]:
    errors = []
    for src, ticket in CRATES:
        errors += _check_crate(root, src, ticket)
    return errors


def _check_crate(root: Path, src: Path, ticket: str) -> list[str]:
    errors = []
    main = src / "main.rs"
    attrs = crate_attributes((root / main).read_text(encoding="utf-8"))
    if not any("warnings" in [x.strip() for x in m.group(1).split(",")]
               for a in attrs if (m := _DENY.match(a))):
        errors.append(f"{main} no lleva #![deny(warnings)] entre sus atributos de crate "
                       f"(RFC-0024, regla 8; {ticket})")
    for f in sorted((root / src).rglob("*.rs")):
        for n, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            for m in _CANCELS.finditer(_without_comments(line)):
                if "warnings" in [x.strip() for x in m.group(1).split(",")]:
                    errors.append(f"{f.relative_to(root)}:{n}: {m.group(0)} anula #![deny(warnings)]; "
                                   "permite el aviso concreto, no todos")
    return errors


# ── Regla 7: // SAFETY: ─────────────────────────────────────────────────────────────────

_HEADER = """# Deuda de `// SAFETY:` en kernel/src (RFC-0024, regla 7; T-214 la congela, T-215 la paga).
# Un bloque `unsafe` sin `// SAFETY:` encima por línea: huella del texto del bloque, fichero y su
# primera línea. Solo puede bajar: scripts/check_rules.py falla si aparece un bloque sin
# documentar que no está aquí (nuevo o modificado) y si queda aquí uno que ya no es deuda.
# Para quitar lo pagado: python3 scripts/check_rules.py --update-debt (nunca añade).
# Solo cuenta la huella; fichero:línea es orientativo y se refresca con --update-debt.
"""


def read_debt(root: Path) -> Counter:
    p = root / DEBT
    if not p.exists():
        return Counter()
    return Counter(l.split("\t", 1)[0] for l in p.read_text(encoding="utf-8").splitlines()
                   if l.strip() and not l.startswith("#"))


def write_debt(root: Path, blocks: list) -> None:
    lines = [f"{b.fingerprint}\t{b.file}:{b.line}\t{b.summary}" for b in blocks]
    (root / DEBT).write_text(_HEADER + "\n".join(lines) + "\n", encoding="utf-8")


def without_document(root: Path) -> list:
    return [b for b in safety_rust.tree_blocks(root, KERNEL) if not b.documented]


def check_safety(root: Path) -> list[str]:
    errors = []
    base = read_debt(root)
    remain = Counter(base)
    pending = without_document(root)
    for b in pending:
        if remain[b.fingerprint] > 0:
            remain[b.fingerprint] -= 1
        else:
            that = "unsafe impl" if b.klass == "impl" else "bloque unsafe"
            errors.append(f"{b.file}:{b.line}: {that} nuevo o modificado sin // SAFETY: encima "
                           f"(RFC-0024, regla 7; T-214): `{b.summary}`")
    extra = sum(remain.values())
    if extra:
        errors.append(f"{DEBT}: {extra} entradas ya no son deuda (documentadas, cambiadas o "
                       "borradas); quítalas con python3 scripts/check_rules.py --update-debt")
    errors += check_levels(root, {b.file for b in pending})
    return errors


def modules_without_debt(root: Path, with_debt: set[str] | None = None) -> dict[str, bool]:
    """Por fichero de kernel/src: True si ni él ni sus submódulos tienen deuda."""
    base = root / KERNEL
    if with_debt is None:
        with_debt = {b.file for b in without_document(root)}
    files = [f.relative_to(base) for f in base.rglob("*.rs")]
    parent = {r: safety_rust.module_parent(base, r) for r in files}
    dirty = {r: (KERNEL / r).as_posix() in with_debt for r in files}
    for r in files:                       # la deuda de un hijo ensucia a sus antepasados
        if dirty[r] and (KERNEL / r).as_posix() in with_debt:
            p = parent[r]
            while p is not None and p in parent:
                dirty[p] = True
                p = parent[p]
    return {(KERNEL / r).as_posix(): not dirty[r] for r in files}


def check_levels(root: Path, with_debt: set[str] | None = None) -> list[str]:
    errors = []
    effective = safety_rust.effective_levels(root, KERNEL)
    for f, clean in sorted(modules_without_debt(root, with_debt).items()):
        level = effective[f]
        if clean and level != "deny":
            errors.append(f"{f}: módulo sin deuda de // SAFETY: sin #![deny({safety_rust.LINT})]; "
                           "añádelo para que clippy lo vigile (T-214)")
        elif not clean and level == "deny":
            errors.append(f"{f}: #![deny({safety_rust.LINT})] en un módulo con deuda (él o un "
                           "submódulo): clippy fallaría; documenta los bloques o quita el atributo")
    return errors


def update_debt(root: Path = ROOT) -> int:
    """Quita de la lista lo que ya no es deuda. No añade: un bloque nuevo sin documentar falla."""
    base = read_debt(root)
    remain, keep, new = Counter(base), [], []
    for b in without_document(root):
        if remain[b.fingerprint] > 0:
            remain[b.fingerprint] -= 1
            keep.append(b)
        else:
            new.append(b)
    for b in new:
        print(f"[FAIL] {b.file}:{b.line}: sin // SAFETY: y no estaba en la deuda; no se añade")
    write_debt(root, keep)
    print(f"[INFO] {DEBT}: {sum(base.values())} -> {len(keep)} entradas")
    return 1 if new else 0


def check(root: Path = ROOT) -> list[str]:
    return check_warnings(root) + check_safety(root)


def main() -> int:
    if "--update-debt" in sys.argv[1:]:
        return update_debt()
    errors = check()
    for e in errors:
        print(f"[FAIL] {e}")
    if errors:
        print(f"Reglas de RFC-0024 incumplidas: {len(errors)}")
        return 1
    print("[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula")
    debt = sum(read_debt(ROOT).values())
    print(f"[PASS] Reglas de RFC-0024: ningún unsafe nuevo o modificado sin // SAFETY: "
          f"(deuda congelada: {debt} en {DEBT}); clippy en deny en los módulos sin deuda")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
