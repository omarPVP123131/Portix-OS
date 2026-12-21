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
DATOS = ROOT / "scripts" / "audit" / "banners.json"
# [2.2.0] Todo el código Rust del núcleo y del userland (antes, tres ficheros
# de la consola: así se colaban `[EPIC-3x-PASS]` en `portix-wl`). `test_posix`
# no emite tokens *PASS*; sus `[TEST N]` se tratan en la etapa 2.
FUENTES = sorted(
    p for base in (ROOT / "kernel" / "src", ROOT / "userland" / "bin", ROOT / "userland" / "crates")
    for p in base.rglob("*.rs") if "target" not in p.parts
)

TOKEN = re.compile(r"\[[A-Z0-9][A-Z0-9_-]*PASS\]")


def cargar_datos():
    return json.loads(DATOS.read_text(encoding="utf-8"))


def tokens_en_codigo(rutas=None):
    """Tokens *PASS* que aparecen literalmente en las fuentes del núcleo."""
    vistos = set()
    for ruta in (rutas if rutas is not None else FUENTES):
        if not ruta.exists():
            continue
        for m in TOKEN.finditer(ruta.read_text(encoding="utf-8", errors="replace")):
            vistos.add(m.group(0))
    return vistos


def tokens_aceptados_por_runner(texto_runner):
    """Tokens que el arnés usa como patrón esperado de una comprobación."""
    # execute_and_verify("cmd", "[TOKEN] ...", "etiqueta")  y  check_pattern("[TOKEN]...")
    patron = re.compile(
        r'execute_and_verify\(\s*"[^"]*"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*\]?)'
        r'|check_pattern\(\s*(r?)"(\[[A-Z0-9][A-Z0-9_-]*\])'
    )
    out = set()
    for m in patron.finditer(texto_runner):
        tok = m.group(1) or m.group(3)
        if tok:
            out.add(tok if tok.endswith("]") else tok + "]")
    return out


class ListaAlDia(unittest.TestCase):
    """Todo token PASS del núcleo tiene que estar clasificado."""

    def test_no_hay_tokens_sin_clasificar(self):
        datos = cargar_datos()
        conocidos = set(datos["banners_nucleo"]["tokens"]) | set(datos.get("reales", {}))
        en_codigo = tokens_en_codigo()
        nuevos = en_codigo - conocidos
        self.assertEqual(
            nuevos, set(),
            "Aparecieron tokens *PASS* en el núcleo que no están clasificados en "
            f"scripts/audit/banners.json: {sorted(nuevos)}. "
            "Decide si son prueba real (y sácalos de la lista) o banner (y mételos).",
        )

    def test_control_negativo_detector_ve_un_banner_nuevo(self):
        """El detector tiene que ser capaz de FALLAR: si no, no prueba nada."""
        conocidos = set(cargar_datos()["banners_nucleo"]["tokens"])
        self.assertNotIn("[EPIC-99-PASS]", conocidos)
        # simulación: un token inventado sería detectado como nuevo
        self.assertTrue({"[EPIC-99-PASS]"} - conocidos)


class RealesCondicionados(unittest.TestCase):
    """Un token «real» sólo vale si se emite tras una comprobación."""

    def test_reales_tras_un_if(self):
        reales = set(cargar_datos().get("reales", {}))
        sueltos, vistos = [], set()
        for ruta in FUENTES:
            lineas = ruta.read_text(encoding="utf-8", errors="replace").splitlines()
            for i, l in enumerate(lineas):
                if l.lstrip().startswith("//"):
                    continue
                for m in TOKEN.finditer(l):
                    tok = m.group(0)
                    if tok not in reales:
                        continue
                    vistos.add(tok)
                    previo = "\n".join(lineas[max(0, i - 12):i + 1])
                    if not re.search(r"\bif\b|\bmatch\b|=>", previo):
                        sueltos.append(f"{ruta.relative_to(ROOT)}:{i + 1} {tok}")
        self.assertEqual(sueltos, [], "Tokens PASS «reales» sin condición delante: " + "; ".join(sueltos))
        self.assertEqual(reales - vistos, set(), "banners.json lista como reales tokens que ya no están en el código")

    def test_control_negativo_un_pass_suelto_se_ve(self):
        lineas = ["fn main() {", '    println!("x");', '    println!("[NUEVO-PASS] siempre");', "}"]
        previo = "\n".join(lineas[:3])
        self.assertIsNone(re.search(r"\bif\b|\bmatch\b|=>", previo))


class RunnerNoAceptaBanners(unittest.TestCase):
    """El arnés no puede dar por buena la salida de un comando de banner."""

    def test_runner_no_comprueba_banners_como_prueba(self):
        datos = cargar_datos()
        comandos_banner = set(datos["banners_nucleo"]["comandos"])
        texto = suite_source()
        culpables = []
        # una línea que lanza un comando de banner y espera un token *PASS*
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        for m in patron.finditer(texto):
            cmd, tok = m.group(1), m.group(2)
            if cmd.strip() in comandos_banner:
                culpables.append(f"{cmd} -> {tok}")
        self.assertEqual(
            culpables, [],
            "El arnés sigue aceptando banners como prueba superada: "
            + "; ".join(culpables),
        )

    def test_control_negativo_el_patron_casa(self):
        """El patrón del control tiene que reconocer el caso que persigue."""
        ejemplo = 'self.execute_and_verify("epic39", "[EPIC-39-PASS]", "Terminal: epic39")'
        patron = re.compile(
            r'execute_and_verify\(\s*"([^"]+)"\s*,\s*"(\[[A-Z0-9][A-Z0-9_-]*PASS\])'
        )
        m = patron.search(ejemplo)
        self.assertIsNotNone(m)
        self.assertEqual(m.group(1), "epic39")



# ---------------------------------------------------------------------------
# [T-106] Rótulos de programas propios que el runner acepta.
# ---------------------------------------------------------------------------

METODOS_RUNNER = {"execute_and_verify", "check_pattern", "wait_for_pattern"}
# Rótulo PASS/OK dentro de lo esperado: `[X-PASS]`, `X-OK`, «100% PASS».
EN_ALCANCE = re.compile(r"PASS\b|[-_]OK\b")
# Órdenes que imprimen un bloque de líneas tras una sola verificación: cada
# línea que el runner lee de su salida entra en el alcance.
ORDENES_DE_BLOQUE = {"test_console", "test_gui"}
ROTULO = re.compile(r"\[[A-Z0-9][A-Z0-9_-]*\]|[A-Z0-9][A-Z0-9-]*-(?:PASS|OK)\b")
VENTANA_GUARDA = 10
COMENTARIO = re.compile(r"^\s*(//|/\*|\*|#|;)")


def _texto(nodo):
    if isinstance(nodo, ast.Constant) and isinstance(nodo.value, str):
        return nodo.value
    if isinstance(nodo, ast.JoinedStr):
        return "".join(p.value if isinstance(p, ast.Constant) else "{}" for p in nodo.values)
    return None


def _datos_llamada(c):
    a = [_texto(x) for x in c.args]
    if c.func.attr == "execute_and_verify":
        cmd, esp, lbl = (a + [None] * 3)[:3]
    elif c.func.attr == "check_pattern":
        cmd, esp, lbl = None, (a + [None])[0], (a + [None, None])[1]
    else:
        cmd, esp, lbl = None, (a + [None])[0], None
    si = next((k.value.id for k in c.keywords if k.arg == "start_idx" and isinstance(k.value, ast.Name)), None)
    return {"linea": c.lineno, "metodo": c.func.attr, "cmd": cmd, "esperado": esp, "etiqueta": lbl, "start_idx": si}


def comprobaciones_de_rotulo(fuente):
    """Comprobaciones del runner en el alcance de T-106, con su contexto.

    Cada elemento lleva el índice tomado justo antes (si entre la toma y la
    comprobación no hay otra `execute_and_verify`), cuántas `check_pattern` leen
    desde ese índice y qué espera la comprobación siguiente.
    """
    salida = []
    for fn in ast.walk(ast.parse(fuente)):
        if not isinstance(fn, ast.FunctionDef):
            continue
        llamadas = sorted(
            (n for n in ast.walk(fn) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
             and n.func.attr in METODOS_RUNNER),
            key=lambda c: (c.lineno, c.col_offset))
        datos = [_datos_llamada(c) for c in llamadas]
        tomas = sorted(
            (n.lineno, t.id) for n in ast.walk(fn)
            if isinstance(n, ast.Assign) and isinstance(n.value, ast.Call) and isinstance(n.value.func, ast.Attribute)
            and n.value.func.attr == "get_log_len" for t in n.targets if isinstance(t, ast.Name))

        def toma_previa(linea):
            previas = [(l, v) for (l, v) in tomas if l < linea]
            if not previas:
                return None
            l0, var = previas[-1]
            if any(d["metodo"] == "execute_and_verify" and l0 < d["linea"] < linea for d in datos):
                return None
            return var

        idx_bloque = {toma_previa(d["linea"]) for d in datos if d["cmd"] in ORDENES_DE_BLOQUE} - {None}
        for k, d in enumerate(datos):
            esp, lbl = d["esperado"], d["etiqueta"]
            if esp is None or lbl is None:
                continue
            if not (EN_ALCANCE.search(esp) or d["cmd"] in ORDENES_DE_BLOQUE
                    or (d["metodo"] == "check_pattern" and d["start_idx"] in idx_bloque)):
                continue
            idx = toma_previa(d["linea"])
            valores = sum(1 for o in datos if o is not d and o["metodo"] == "check_pattern"
                          and idx is not None and o["start_idx"] == idx)
            siguiente = datos[k + 1]["esperado"] if k + 1 < len(datos) else None
            salida.append(dict(d, idx=idx, valores=valores, siguiente=siguiente))
    return salida


def rotulo_de(esperado):
    limpio = esperado.replace("\\", "")
    m = ROTULO.search(limpio)
    return m.group(0) if m else limpio


def lineas_sin_guarda(texto_emisor, rotulo, guardas):
    """Líneas (1-based) que imprimen `rotulo` sin ninguna de `guardas` en la
    misma línea o en las VENTANA_GUARDA anteriores. Devuelve también cuántas
    líneas emisoras hay (cero emisoras también es un fallo)."""
    lineas = texto_emisor.splitlines()
    sin, emisoras = [], 0
    for i, l in enumerate(lineas):
        if rotulo not in l or COMENTARIO.match(l):
            continue
        emisoras += 1
        previo = "\n".join(lineas[max(0, i - VENTANA_GUARDA):i + 1])
        if not any(g in previo for g in guardas):
            sin.append(i + 1)
    return sin, emisoras


def fallos_de_rotulos(fuente_runner, datos, raiz=ROOT):
    """Lista de problemas; vacía si cada comprobación cumple su clase."""
    rr = datos.get("rotulos_runner", {})
    revisadas, emisores = rr.get("comprobaciones", {}), rr.get("emisores", {})
    reales = set(datos.get("reales", {}))
    problemas, vistas = [], set()
    for c in comprobaciones_de_rotulo(fuente_runner):
        lbl, rot = c["etiqueta"], rotulo_de(c["esperado"])
        vistas.add(lbl)
        clase = revisadas.get(lbl)
        donde = f"runner:{c['linea']} «{lbl[:60]}» ({rot[:50]})"
        if clase is None:
            problemas.append(f"{donde}: sin revisar en banners.json")
        elif clase == "real":
            if rot not in reales:
                problemas.append(f"{donde}: clase 'real' pero el token no está en 'reales'")
        elif clase in ("condicional", "dato"):
            e = emisores.get(rot)
            if e is None:
                problemas.append(f"{donde}: falta su emisor en 'emisores'")
                continue
            ruta = raiz / e["fichero"]
            if not ruta.exists():
                problemas.append(f"{donde}: el emisor {e['fichero']} no existe")
                continue
            texto = ruta.read_text(encoding="utf-8", errors="replace")
            if clase == "condicional":
                sin, n = lineas_sin_guarda(texto, rot, e["guardas"])
                if n == 0:
                    problemas.append(f"{donde}: {e['fichero']} ya no imprime el rótulo")
                for ln in sin:
                    problemas.append(f"{donde}: {e['fichero']}:{ln} lo imprime sin guarda")
            else:
                malas = [i + 1 for i, l in enumerate(texto.splitlines()) if rot in l and e["solo_en"] not in l]
                if malas or e["solo_en"] not in texto:
                    problemas.append(f"{donde}: {e['fichero']} imprime el dato por su cuenta (líneas {malas})")
        elif isinstance(clase, dict) and "valores" in clase:
            if c["valores"] < clase["valores"]:
                problemas.append(f"{donde}: lee {c['valores']} valores y se exigen {clase['valores']}")
        elif isinstance(clase, dict) and "efecto" in clase:
            if c["siguiente"] != clase["efecto"]:
                problemas.append(f"{donde}: la comprobación siguiente no verifica el efecto «{clase['efecto']}»")
        else:
            problemas.append(f"{donde}: clase desconocida {clase!r}")
    for lbl in sorted(set(revisadas) - vistas):
        problemas.append(f"banners.json revisa «{lbl[:70]}», que ya no está en el runner")
    # Fuera de las llamadas (tablas de tuplas, bucles): todo token PASS/OK del
    # runner tiene que ser de una comprobación revisada o de la lista 'reales'.
    conocidos = {rotulo_de(c["esperado"]) for c in comprobaciones_de_rotulo(fuente_runner)} | reales
    for n in ast.walk(ast.parse(fuente_runner)):
        if isinstance(n, ast.Constant) and isinstance(n.value, str):
            for m in re.finditer(r"\[[A-Z0-9][A-Z0-9_-]*(?:PASS|OK)\]", n.value):
                if m.group(0) not in conocidos:
                    problemas.append(f"runner:{n.lineno} usa {m.group(0)} fuera de una comprobación revisada")
    return problemas


class RotulosDelRunner(unittest.TestCase):
    """[T-106] Ningún PASS/OK de un programa propio vale sólo por aparecer."""

    def test_cada_rotulo_cumple_su_clase(self):
        problemas = fallos_de_rotulos(suite_source(), cargar_datos())
        self.assertEqual(problemas, [], "Rótulos del runner sin respaldo:\n  " + "\n  ".join(problemas))

    def test_el_alcance_no_esta_vacio(self):
        """Si el extractor dejara de ver las llamadas, el test pasaría sin mirar nada."""
        n = len(comprobaciones_de_rotulo(suite_source()))
        self.assertGreaterEqual(n, 60)

    # --- controles negativos: cada regla tiene que poder fallar -----------------

    RUNNER_FALSO = (
        "class R:\n"
        "    def f(self):\n"
        "        idx_a = self.get_log_len()\n"
        "        self.execute_and_verify('run a', '[A-PASS] todo', 'A: termina')\n"
        "        self.check_pattern('a=1', 'A: valor', start_idx=idx_a)\n"
        "        idx_ui = self.get_log_len()\n"
        "        self.execute_and_verify('test_console', 'UI: 100% PASS', 'UI: todo')\n"
        "        self.check_pattern('Menu: abre', 'UI: menu', start_idx=idx_ui)\n"
    )

    def _datos(self, comprobaciones, emisores=None):
        return {"reales": {}, "rotulos_runner": {"comprobaciones": comprobaciones, "emisores": emisores or {}}}

    def test_control_negativo_rotulo_sin_revisar(self):
        p = fallos_de_rotulos(self.RUNNER_FALSO, self._datos({}))
        self.assertTrue(any("A: termina" in x and "sin revisar" in x for x in p), p)
        self.assertTrue(any("UI: menu" in x and "sin revisar" in x for x in p), p)

    def test_control_negativo_pocos_valores(self):
        datos = self._datos({"A: termina": {"valores": 2}, "UI: todo": "real", "UI: menu": "real"})
        p = fallos_de_rotulos(self.RUNNER_FALSO, datos)
        self.assertTrue(any("lee 1 valores y se exigen 2" in x for x in p), p)

    def test_control_negativo_rotulo_sin_guarda(self):
        guion = "B=/bin/busybox\nfor i in 1 2; do\n  if [ \"$x\" = y ]; then echo ok; fi\ndone\necho \"[A-PASS] todo\"\n"
        self.assertEqual(lineas_sin_guarda(guion, "[A-PASS]", ['if [ "$fallos" = 0 ]; then']), ([5], 1))
        guion_bien = guion.replace('echo "[A-PASS] todo"', 'if [ "$fallos" = 0 ]; then\n  echo "[A-PASS] todo"\nfi')
        self.assertEqual(lineas_sin_guarda(guion_bien, "[A-PASS]", ['if [ "$fallos" = 0 ]; then']), ([], 1))
        # un comentario que menciona el rótulo no cuenta como emisor
        self.assertEqual(lineas_sin_guarda("# imprime [A-PASS]\n", "[A-PASS]", ["x"]), ([], 0))

    def test_control_negativo_entrada_obsoleta(self):
        datos = self._datos({"A: termina": {"valores": 1}, "UI: todo": "real", "UI: menu": "real", "B: ya no existe": "real"})
        p = fallos_de_rotulos(self.RUNNER_FALSO, datos)
        self.assertTrue(any("B: ya no existe" in x for x in p), p)

if __name__ == "__main__":
    unittest.main()
