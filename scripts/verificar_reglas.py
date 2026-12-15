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
    lista de deuda (`scripts/deuda_safety.txt`). Un bloque se identifica por el hash de su texto:
    uno nuevo, o uno de la lista al que se le cambia algo, ya no está en ella y falla;
  - la lista solo baja: si tiene entradas que ya no son deuda (documentadas o borradas), falla
    hasta que se quitan con `--actualizar-deuda`, que nunca añade;
  - `clippy::undocumented_unsafe_blocks` está en `deny` exactamente en los módulos sin deuda
    (el módulo y sus submódulos): la CI pasa clippy con ese lint (`scripts/clippy_safety.py`).

Uso: python3 scripts/verificar_reglas.py [--actualizar-deuda]
"""
from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import safety_rust  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
NUCLEO = Path("kernel/src")
MAIN = NUCLEO / "main.rs"
CARGADOR = Path("boot/efi/src")
# (directorio de fuentes, ticket que puso la regla)
CRATES = ((NUCLEO, "T-096"), (CARGADOR, "T-218"))
DEUDA = Path("scripts/deuda_safety.txt")

_DENY = re.compile(r"^#!\[deny\(([^)]*)\)\]")
_ANULA = re.compile(r"#!?\[(?:allow|warn|expect)\(([^)]*)\)\]")


def _sin_comentarios(linea: str) -> str:
    i = linea.find("//")
    return linea if i < 0 else linea[:i]


def atributos_de_crate(texto: str) -> list[str]:
    """Las líneas `#![...]` del principio del fichero (las de crate), sin comentarios."""
    atributos = []
    for linea in texto.splitlines():
        s = _sin_comentarios(linea).strip()
        if not s:
            continue
        if s.startswith("#!["):
            atributos.append(s)
            continue
        break
    return atributos


def comprobar_avisos(raiz: Path) -> list[str]:
    errores = []
    for src, ticket in CRATES:
        errores += _comprobar_crate(raiz, src, ticket)
    return errores


def _comprobar_crate(raiz: Path, src: Path, ticket: str) -> list[str]:
    errores = []
    main = src / "main.rs"
    attrs = atributos_de_crate((raiz / main).read_text(encoding="utf-8"))
    if not any("warnings" in [x.strip() for x in m.group(1).split(",")]
               for a in attrs if (m := _DENY.match(a))):
        errores.append(f"{main} no lleva #![deny(warnings)] entre sus atributos de crate "
                       f"(RFC-0024, regla 8; {ticket})")
    for f in sorted((raiz / src).rglob("*.rs")):
        for n, linea in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            for m in _ANULA.finditer(_sin_comentarios(linea)):
                if "warnings" in [x.strip() for x in m.group(1).split(",")]:
                    errores.append(f"{f.relative_to(raiz)}:{n}: {m.group(0)} anula #![deny(warnings)]; "
                                   "permite el aviso concreto, no todos")
    return errores


# ── Regla 7: // SAFETY: ─────────────────────────────────────────────────────────────────

_CABECERA = """# Deuda de `// SAFETY:` en kernel/src (RFC-0024, regla 7; T-214 la congela, T-215 la paga).
# Un bloque `unsafe` sin `// SAFETY:` encima por línea: huella del texto del bloque, fichero y su
# primera línea. Solo puede bajar: scripts/verificar_reglas.py falla si aparece un bloque sin
# documentar que no está aquí (nuevo o modificado) y si queda aquí uno que ya no es deuda.
# Para quitar lo pagado: python3 scripts/verificar_reglas.py --actualizar-deuda (nunca añade).
# Solo cuenta la huella; fichero:línea es orientativo y se refresca con --actualizar-deuda.
"""


def leer_deuda(raiz: Path) -> Counter:
    p = raiz / DEUDA
    if not p.exists():
        return Counter()
    return Counter(l.split("\t", 1)[0] for l in p.read_text(encoding="utf-8").splitlines()
                   if l.strip() and not l.startswith("#"))


def escribir_deuda(raiz: Path, bloques: list) -> None:
    lineas = [f"{b.huella}\t{b.fichero}:{b.linea}\t{b.resumen}" for b in bloques]
    (raiz / DEUDA).write_text(_CABECERA + "\n".join(lineas) + "\n", encoding="utf-8")


def sin_documentar(raiz: Path) -> list:
    return [b for b in safety_rust.bloques_del_arbol(raiz, NUCLEO) if not b.documentado]


def comprobar_safety(raiz: Path) -> list[str]:
    errores = []
    base = leer_deuda(raiz)
    quedan = Counter(base)
    pendientes = sin_documentar(raiz)
    for b in pendientes:
        if quedan[b.huella] > 0:
            quedan[b.huella] -= 1
        else:
            que = "unsafe impl" if b.clase == "impl" else "bloque unsafe"
            errores.append(f"{b.fichero}:{b.linea}: {que} nuevo o modificado sin // SAFETY: encima "
                           f"(RFC-0024, regla 7; T-214): `{b.resumen}`")
    sobran = sum(quedan.values())
    if sobran:
        errores.append(f"{DEUDA}: {sobran} entradas ya no son deuda (documentadas, cambiadas o "
                       "borradas); quítalas con python3 scripts/verificar_reglas.py --actualizar-deuda")
    errores += comprobar_niveles(raiz, {b.fichero for b in pendientes})
    return errores


def modulos_sin_deuda(raiz: Path, con_deuda: set[str] | None = None) -> dict[str, bool]:
    """Por fichero de kernel/src: True si ni él ni sus submódulos tienen deuda."""
    base = raiz / NUCLEO
    if con_deuda is None:
        con_deuda = {b.fichero for b in sin_documentar(raiz)}
    ficheros = [f.relative_to(base) for f in base.rglob("*.rs")]
    padre = {r: safety_rust.modulo_padre(base, r) for r in ficheros}
    sucio = {r: (NUCLEO / r).as_posix() in con_deuda for r in ficheros}
    for r in ficheros:                       # la deuda de un hijo ensucia a sus antepasados
        if sucio[r] and (NUCLEO / r).as_posix() in con_deuda:
            p = padre[r]
            while p is not None and p in padre:
                sucio[p] = True
                p = padre[p]
    return {(NUCLEO / r).as_posix(): not sucio[r] for r in ficheros}


def comprobar_niveles(raiz: Path, con_deuda: set[str] | None = None) -> list[str]:
    errores = []
    efectivo = safety_rust.niveles_efectivos(raiz, NUCLEO)
    for f, limpio in sorted(modulos_sin_deuda(raiz, con_deuda).items()):
        nivel = efectivo[f]
        if limpio and nivel != "deny":
            errores.append(f"{f}: módulo sin deuda de // SAFETY: sin #![deny({safety_rust.LINT})]; "
                           "añádelo para que clippy lo vigile (T-214)")
        elif not limpio and nivel == "deny":
            errores.append(f"{f}: #![deny({safety_rust.LINT})] en un módulo con deuda (él o un "
                           "submódulo): clippy fallaría; documenta los bloques o quita el atributo")
    return errores


def actualizar_deuda(raiz: Path = RAIZ) -> int:
    """Quita de la lista lo que ya no es deuda. No añade: un bloque nuevo sin documentar falla."""
    base = leer_deuda(raiz)
    quedan, conservar, nuevos = Counter(base), [], []
    for b in sin_documentar(raiz):
        if quedan[b.huella] > 0:
            quedan[b.huella] -= 1
            conservar.append(b)
        else:
            nuevos.append(b)
    for b in nuevos:
        print(f"[FAIL] {b.fichero}:{b.linea}: sin // SAFETY: y no estaba en la deuda; no se añade")
    escribir_deuda(raiz, conservar)
    print(f"[INFO] {DEUDA}: {sum(base.values())} -> {len(conservar)} entradas")
    return 1 if nuevos else 0


def comprobar(raiz: Path = RAIZ) -> list[str]:
    return comprobar_avisos(raiz) + comprobar_safety(raiz)


def main() -> int:
    if "--actualizar-deuda" in sys.argv[1:]:
        return actualizar_deuda()
    errores = comprobar()
    for e in errores:
        print(f"[FAIL] {e}")
    if errores:
        print(f"Reglas de RFC-0024 incumplidas: {len(errores)}")
        return 1
    print("[PASS] Reglas de RFC-0024: el núcleo y el cargador UEFI compilan con #![deny(warnings)] y nada lo anula")
    deuda = sum(leer_deuda(RAIZ).values())
    print(f"[PASS] Reglas de RFC-0024: ningún unsafe nuevo o modificado sin // SAFETY: "
          f"(deuda congelada: {deuda} en {DEUDA}); clippy en deny en los módulos sin deuda")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
