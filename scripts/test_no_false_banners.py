"""Control anti-banner: impide que un PASS sin prueba vuelva a colarse.

[Auditoría 12-11-2026] Se descubrió que 38 comandos de consola del núcleo
imprimían `[EPIC-NN-PASS]` como cadena fija y que el arnés los aceptaba como
prueba superada. Este control existe para que eso no pueda repetirse sin que
alguna prueba se ponga roja.

Qué comprueba:
  1. La lista `scripts/audit/banners.json` está al día respecto al código:
     si aparece un token `*PASS*` nuevo en el núcleo y no está clasificado,
     FALLA (obliga a decidir si es real o es banner).
  2. `headless_runner.py` no acepta como PASS ningún token marcado como banner.
  3. [T-106] Toda comprobación del runner que espera un rótulo PASS/OK de un
     programa propio (o una línea de `test_console`) está revisada en la sección
     `rotulos_runner` de `banners.json` y cumple su clase: el emisor lo imprime
     tras una guarda, el runner lee además valores, verifica el efecto, etc.

Los controles negativos garantizan que la prueba de verdad puede fallar: se
inyecta un banner falso y el detector debe verlo.
"""
import ast
import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from headless.source import suite_source  # noqa: E402  [T-272] el runner es un paquete

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "scripts" / "audit" / "banners.json"
# [2.2.0] Todo el código Rust del núcleo y del userland (antes, tres ficheros
# de la consola: así se colaban `[EPIC-3x-PASS]` en `portix-wl`). `test_posix`
# no emite tokens *PASS*; sus `[TEST N]` se tratan en la etapa 2.
SOURCES = sorted(
    p for base in (ROOT / "kernel" / "src", ROOT / "userland" / "bin", ROOT / "userland" / "crates")
    for p in base.rglob("*.rs") if "target" not in p.parts
)

TOKEN = re.compile(r"\[[A-Z0-9][A-Z0-9_-]*PASS\]")


def load_data():
    return json.loads(DATA.read_text(encoding="utf-8"))


def tokens_in_code(paths=None):
    """Tokens *PASS* que aparecen literalmente en las fuentes del núcleo."""
    seen = set()
    for path in (paths if paths is not None else SOURCES):
        if not path.exists():
            continue
        for m in TOKEN.finditer(path.read_text(encoding="utf-8", errors="replace")):
            seen.add(m.group(0))
    return seen


def accepted_tokens_by_runner(text_runner):
    """Tokens que el arnés usa como patrón esperado de una comprobación."""
    # execute_and_verify("cmd", "[TOKEN] ...", "etiqueta")  y  check_pattern("[TOKEN]...")
    patron = re.compile(
        r'execute_and_verify\(\s*"[^"]*"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*\]?)'
        r'|check_pattern\(\s*(r?)"(\[[A-Z0-9][A-Z0-9_-]*\])'
    )
    out = set()
    for m in patron.finditer(text_runner):
        tok = m.group(1) or m.group(3)
        if tok:
            out.add(tok if tok.endswith("]") else tok + "]")
    return out


class UpToDateList(unittest.TestCase):
    """Todo token PASS del núcleo tiene que estar clasificado."""

    def test_no_there_is_tokens_without_classify(self):
        data = load_data()
        known = set(data["banners_nucleo"]["tokens"]) | set(data.get("reales", {}))
        in_code = tokens_in_code()
        new = in_code - known
        self.assertEqual(
            new, set(),
            "Aparecieron tokens *PASS* en el núcleo que no están clasificados en "
            f"scripts/audit/banners.json: {sorted(new)}. "
            "Decide si son prueba real (y sácalos de la lista) o banner (y mételos).",
        )

    def test_control_negative_detector_sees_banner_new(self):
        """El detector tiene que ser capaz de FALLAR: si no, no prueba nada."""
        known = set(load_data()["banners_nucleo"]["tokens"])
        self.assertNotIn("[EPIC-99-PASS]", known)
        # simulación: un token inventado sería detectado como nuevo
        self.assertTrue({"[EPIC-99-PASS]"} - known)


class RealConditional(unittest.TestCase):
    """Un token «real» sólo vale si se emite tras una comprobación."""

    def test_real_after_if(self):
        real = set(load_data().get("reales", {}))
        loose, seen = [], set()
        for path in SOURCES:
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            for i, l in enumerate(lines):
                if l.lstrip().startswith("//"):
                    continue
                for m in TOKEN.finditer(l):
                    tok = m.group(0)
                    if tok not in real:
                        continue
                    seen.add(tok)
                    previous = "\n".join(lines[max(0, i - 12):i + 1])
                    if not re.search(r"\bif\b|\bmatch\b|=>", previous):
                        loose.append(f"{path.relative_to(ROOT)}:{i + 1} {tok}")
        self.assertEqual(loose, [], "Tokens PASS «reales» sin condición delante: " + "; ".join(loose))
        self.assertEqual(real - seen, set(), "banners.json lista como reales tokens que ya no están en el código")

    def test_control_negative_pass_loose_sees(self):
        lines = ["fn main() {", '    println!("x");', '    println!("[NUEVO-PASS] siempre");', "}"]
        previous = "\n".join(lines[:3])
        self.assertIsNone(re.search(r"\bif\b|\bmatch\b|=>", previous))


class RunnerNoAcceptsBanners(unittest.TestCase):
    """El arnés no puede dar por buena la salida de un comando de banner."""

    def test_runner_no_checks_banners_as_test(self):
        data = load_data()
        commands_banner = set(data["banners_nucleo"]["comandos"])
        text = suite_source()
        culprits = []
        # una línea que lanza un comando de banner y espera un token *PASS*
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        for m in patron.finditer(text):
            cmd, tok = m.group(1), m.group(2)
            if cmd.strip() in commands_banner:
                culprits.append(f"{cmd} -> {tok}")
        self.assertEqual(
            culprits, [],
            "El arnés sigue aceptando banners como prueba superada: "
            + "; ".join(culprits),
        )

    def test_control_negative_pattern_matches(self):
        """El patrón del control tiene que reconocer el caso que persigue."""
        example = 'self.execute_and_verify("epic39", "[EPIC-39-PASS]", "Terminal: epic39")'
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        m = patron.search(example)
        self.assertIsNotNone(m)
        self.assertEqual(m.group(1), "epic39")



# ---------------------------------------------------------------------------
# [T-106] Rótulos de programas propios que el runner acepta.
# ---------------------------------------------------------------------------

METHODS_RUNNER = {"execute_and_verify", "check_pattern", "wait_for_pattern"}
# Rótulo PASS/OK dentro de lo esperado: `[X-PASS]`, `X-OK`, «100% PASS».
IN_SCOPE = re.compile(r"PASS\b|[-_]OK\b")
# Órdenes que imprimen un bloque de líneas tras una sola verificación: cada
# línea que el runner lee de su salida entra en el alcance.
BLOCK_COMMANDS = {"test_console", "test_gui"}
LABEL = re.compile(r"\[[A-Z0-9][A-Z0-9_-]*\]|[A-Z0-9][A-Z0-9-]*-(?:PASS|OK)\b")
WINDOW_GUARD = 10
COMMENT = re.compile(r"^\s*(//|/\*|\*|#|;)")


def _text(node):
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return node.value
    if isinstance(node, ast.JoinedStr):
        return "".join(p.value if isinstance(p, ast.Constant) else "{}" for p in node.values)
    return None


def _data_call(c):
    a = [_text(x) for x in c.args]
    if c.func.attr == "execute_and_verify":
        cmd, esp, lbl = (a + [None] * 3)[:3]
    elif c.func.attr == "check_pattern":
        cmd, esp, lbl = None, (a + [None])[0], (a + [None, None])[1]
    else:
        cmd, esp, lbl = None, (a + [None])[0], None
    si = next((k.value.id for k in c.keywords if k.arg == "start_idx" and isinstance(k.value, ast.Name)), None)
    return {"linea": c.lineno, "metodo": c.func.attr, "cmd": cmd, "esperado": esp, "etiqueta": lbl, "start_idx": si}


def label_checks(source):
    """Comprobaciones del runner en el alcance de T-106, con su contexto.

    Cada elemento lleva el índice tomado justo antes (si entre la toma y la
    comprobación no hay otra `execute_and_verify`), cuántas `check_pattern` leen
    desde ese índice y qué espera la comprobación siguiente.
    """
    output = []
    for fn in ast.walk(ast.parse(source)):
        if not isinstance(fn, ast.FunctionDef):
            continue
        calls = sorted(
            (n for n in ast.walk(fn) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
             and n.func.attr in METHODS_RUNNER),
            key=lambda c: (c.lineno, c.col_offset))
        data = [_data_call(c) for c in calls]
        takes = sorted(
            (n.lineno, t.id) for n in ast.walk(fn)
            if isinstance(n, ast.Assign) and isinstance(n.value, ast.Call) and isinstance(n.value.func, ast.Attribute)
            and n.value.func.attr == "get_log_len" for t in n.targets if isinstance(t, ast.Name))

        def takes_previous(line):
            previous = [(l, v) for (l, v) in takes if l < line]
            if not previous:
                return None
            l0, var = previous[-1]
            if any(d["metodo"] == "execute_and_verify" and l0 < d["linea"] < line for d in data):
                return None
            return var

        idx_block = {takes_previous(d["linea"]) for d in data if d["cmd"] in BLOCK_COMMANDS} - {None}
        for k, d in enumerate(data):
            esp, lbl = d["esperado"], d["etiqueta"]
            if esp is None or lbl is None:
                continue
            if not (IN_SCOPE.search(esp) or d["cmd"] in BLOCK_COMMANDS
                    or (d["metodo"] == "check_pattern" and d["start_idx"] in idx_block)):
                continue
            idx = takes_previous(d["linea"])
            values = sum(1 for o in data if o is not d and o["metodo"] == "check_pattern"
                          and idx is not None and o["start_idx"] == idx)
            next_item = data[k + 1]["esperado"] if k + 1 < len(data) else None
            output.append(dict(d, idx=idx, values=values, next=next_item))
    return output


def label_of(expected):
    clean = expected.replace("\\", "")
    m = LABEL.search(clean)
    return m.group(0) if m else clean


def lines_without_guard(text_emitter, label, guards):
    """Líneas (1-based) que imprimen `rotulo` sin ninguna de `guardas` en la
    misma línea o en las WINDOW_GUARD anteriores. Devuelve también cuántas
    líneas emisoras hay (cero emisoras también es un fallo)."""
    lines = text_emitter.splitlines()
    without, emitters = [], 0
    for i, l in enumerate(lines):
        if label not in l or COMMENT.match(l):
            continue
        emitters += 1
        previous = "\n".join(lines[max(0, i - WINDOW_GUARD):i + 1])
        if not any(g in previous for g in guards):
            without.append(i + 1)
    return without, emitters


def labels_failures(source_runner, data, root=ROOT):
    """Lista de problemas; vacía si cada comprobación cumple su clase."""
    rr = data.get("rotulos_runner", {})
    reviewed, emitters = rr.get("comprobaciones", {}), rr.get("emisores", {})
    real = set(data.get("reales", {}))
    problems, views = [], set()
    for c in label_checks(source_runner):
        lbl, rot = c["etiqueta"], label_of(c["esperado"])
        views.add(lbl)
        klass = reviewed.get(lbl)
        where = f"runner:{c['linea']} «{lbl[:60]}» ({rot[:50]})"
        if klass is None:
            problems.append(f"{where}: sin revisar en banners.json")
        elif klass == "real":
            if rot not in real:
                problems.append(f"{where}: clase 'real' pero el token no está en 'reales'")
        elif klass in ("condicional", "dato"):
            e = emitters.get(rot)
            if e is None:
                problems.append(f"{where}: falta su emisor en 'emisores'")
                continue
            path = root / e["fichero"]
            if not path.exists():
                problems.append(f"{where}: el emisor {e['fichero']} no existe")
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            if klass == "condicional":
                without, n = lines_without_guard(text, rot, e["guardas"])
                if n == 0:
                    problems.append(f"{where}: {e['fichero']} ya no imprime el rótulo")
                for ln in without:
                    problems.append(f"{where}: {e['fichero']}:{ln} lo imprime sin guarda")
            else:
                bad = [i + 1 for i, l in enumerate(text.splitlines()) if rot in l and e["solo_en"] not in l]
                if bad or e["solo_en"] not in text:
                    problems.append(f"{where}: {e['fichero']} imprime el dato por su cuenta (líneas {bad})")
        elif isinstance(klass, dict) and "valores" in klass:
            if c["values"] < klass["valores"]:
                problems.append(f"{where}: lee {c['values']} valores y se exigen {klass['valores']}")
        elif isinstance(klass, dict) and "efecto" in klass:
            if c["next"] != klass["efecto"]:
                problems.append(f"{where}: la comprobación siguiente no verifica el efecto «{klass['efecto']}»")
        else:
            problems.append(f"{where}: clase desconocida {klass!r}")
    for lbl in sorted(set(reviewed) - views):
        problems.append(f"banners.json revisa «{lbl[:70]}», que ya no está en el runner")
    # Fuera de las llamadas (tablas de tuplas, bucles): todo token PASS/OK del
    # runner tiene que ser de una comprobación revisada o de la lista 'reales'.
    known = {label_of(c["esperado"]) for c in label_checks(source_runner)} | real
    for n in ast.walk(ast.parse(source_runner)):
        if isinstance(n, ast.Constant) and isinstance(n.value, str):
            for m in re.finditer(r"\[[A-Z0-9][A-Z0-9_-]*(?:PASS|OK)\]", n.value):
                if m.group(0) not in known:
                    problems.append(f"runner:{n.lineno} usa {m.group(0)} fuera de una comprobación revisada")
    return problems


class RunnerLabels(unittest.TestCase):
    """[T-106] Ningún PASS/OK de un programa propio vale sólo por aparecer."""

    def test_each_label_meets_its_class(self):
        problems = labels_failures(suite_source(), load_data())
        self.assertEqual(problems, [], "Rótulos del runner sin respaldo:\n  " + "\n  ".join(problems))

    def test_scope_no_this_empty(self):
        """Si el extractor dejara de ver las llamadas, el test pasaría sin mirar nada."""
        n = len(label_checks(suite_source()))
        self.assertGreaterEqual(n, 60)

    # --- controles negativos: cada regla tiene que poder fallar -----------------

    FAKE_RUNNER = (
        "class R:\n"
        "    def f(self):\n"
        "        idx_a = self.get_log_len()\n"
        "        self.execute_and_verify('run a', '[A-PASS] todo', 'A: termina')\n"
        "        self.check_pattern('a=1', 'A: valor', start_idx=idx_a)\n"
        "        idx_ui = self.get_log_len()\n"
        "        self.execute_and_verify('test_console', 'UI: 100% PASS', 'UI: todo')\n"
        "        self.check_pattern('Menu: abre', 'UI: menu', start_idx=idx_ui)\n"
    )

    def _data(self, checks, emitters=None):
        return {"reales": {}, "rotulos_runner": {"comprobaciones": checks, "emisores": emitters or {}}}

    def test_control_negative_label_without_review(self):
        p = labels_failures(self.FAKE_RUNNER, self._data({}))
        self.assertTrue(any("A: termina" in x and "sin revisar" in x for x in p), p)
        self.assertTrue(any("UI: menu" in x and "sin revisar" in x for x in p), p)

    def test_control_negative_few_values(self):
        data = self._data({"A: termina": {"valores": 2}, "UI: todo": "real", "UI: menu": "real"})
        p = labels_failures(self.FAKE_RUNNER, data)
        self.assertTrue(any("lee 1 valores y se exigen 2" in x for x in p), p)

    def test_control_negative_label_without_guard(self):
        script = "B=/bin/busybox\nfor i in 1 2; do\n  if [ \"$x\" = y ]; then echo ok; fi\ndone\necho \"[A-PASS] todo\"\n"
        self.assertEqual(lines_without_guard(script, "[A-PASS]", ['if [ "$fallos" = 0 ]; then']), ([5], 1))
        script_ok = script.replace('echo "[A-PASS] todo"', 'if [ "$fallos" = 0 ]; then\n  echo "[A-PASS] todo"\nfi')
        self.assertEqual(lines_without_guard(script_ok, "[A-PASS]", ['if [ "$fallos" = 0 ]; then']), ([], 1))
        # un comentario que menciona el rótulo no cuenta como emisor
        self.assertEqual(lines_without_guard("# imprime [A-PASS]\n", "[A-PASS]", ["x"]), ([], 0))

    def test_control_negative_entry_obsolete(self):
        data = self._data({"A: termina": {"valores": 1}, "UI: todo": "real", "UI: menu": "real", "B: ya no existe": "real"})
        p = labels_failures(self.FAKE_RUNNER, data)
        self.assertTrue(any("B: ya no existe" in x for x in p), p)

if __name__ == "__main__":
    unittest.main()
