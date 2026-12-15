"""Pruebas de scripts/verificar_reglas.py (RFC-0024): reglas de código comprobables."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import safety_rust as sr  # noqa: E402
import verificar_reglas as v  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]


class VerificarAvisos(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for src, _ in v.CRATES:
            shutil.copytree(RAIZ / src, self.tmp / src)
        (self.tmp / v.DEUDA).parent.mkdir(parents=True)
        shutil.copy(RAIZ / v.DEUDA, self.tmp / v.DEUDA)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def cambiar(self, rel, viejo, nuevo):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(viejo, s)
        p.write_text(s.replace(viejo, nuevo, 1), encoding="utf-8")

    def test_el_arbol_real_cumple(self):
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_sin_deny_warnings_falla(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]\n", "")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("no lleva #![deny(warnings)]", errores[0])

    def test_deny_comentado_no_cuenta(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]", "// #![deny(warnings)]")
        self.assertTrue(any("no lleva" in e for e in v.comprobar(self.tmp)))

    def test_deny_despues_del_codigo_no_es_de_crate(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]\n", "")
        p = self.tmp / v.MAIN
        p.write_text(p.read_text(encoding="utf-8") + "\n#![deny(warnings)]\n", encoding="utf-8")
        self.assertTrue(any("no lleva" in e for e in v.comprobar(self.tmp)))

    def test_deny_en_lista_cuenta(self):
        self.cambiar(v.MAIN, "#![deny(warnings)]", "#![deny(unsafe_op_in_unsafe_fn, warnings)]")
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_allow_warnings_en_un_modulo_falla(self):
        rel = v.NUCLEO / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text("#![allow(warnings)]\n" + p.read_text(encoding="utf-8"), encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("ab_slot.rs:1", errores[0])

    def test_allow_de_un_aviso_concreto_vale(self):
        rel = v.NUCLEO / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text(p.read_text(encoding="utf-8") + "\n#[allow(unused_variables)]\nfn x() {}\n", encoding="utf-8")
        self.assertEqual(v.comprobar(self.tmp), [])

    def test_cargador_sin_deny_warnings_falla(self):
        self.cambiar(v.CARGADOR / "main.rs", "#![deny(warnings)]\n", "")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("boot/efi/src/main.rs no lleva", errores[0])
        self.assertIn("T-218", errores[0])

    def test_allow_warnings_en_el_cargador_falla(self):
        p = self.tmp / v.CARGADOR / "main.rs"
        p.write_text(p.read_text(encoding="utf-8") + "\n#[allow(warnings)]\nfn x() {}\n", encoding="utf-8")
        errores = v.comprobar(self.tmp)
        self.assertEqual(len(errores), 1)
        self.assertIn("boot/efi/src/main.rs:", errores[0])



# ── Regla 7 (T-214): // SAFETY: en los bloques unsafe ─────────────────────────────────────

DENY = "#![deny(clippy::undocumented_unsafe_blocks)]\n"


class Lexico(unittest.TestCase):
    def clases(self, texto):
        return [(b.clase, b.linea, b.documentado) for b in sr.bloques_de(texto, "x.rs")]

    def test_blanquear_conserva_longitud_y_lineas(self):
        t = 'let a = "uno\ndos"; // c\n/* x\n y */ fn f() {}\n'
        c = sr.blanquear(t)
        self.assertEqual(len(c), len(t))
        self.assertEqual(c.count("\n"), t.count("\n"))
        self.assertIn("fn f() {}", c)

    def test_unsafe_en_cadenas_caracteres_y_comentarios_no_cuenta(self):
        t = ('let a = "unsafe { x }"; let e = "\\"unsafe {"; let r = r#"unsafe { "q" }"#;\n'
             'let b = br"unsafe {"; let c = \'{\'; let d = \'\\\'\';\n'
             '// unsafe { x }\n/* unsafe { /* anidado */ unsafe { } */\n')
        self.assertEqual(self.clases(t), [])

    def test_lifetimes_y_etiquetas_no_abren_caracteres(self):
        t = "fn f<'a>(x: &'a u8) -> u8 {\n    'bucle: loop { break 'bucle; }\n    unsafe { *x }\n}\n"
        self.assertEqual(self.clases(t), [("bloque", 3, False)])

    def test_llaves_en_cadenas_dentro_del_bloque(self):
        t = 'unsafe { f("}") }\nunsafe { g(\'}\') }\n'
        bl = sr.bloques_de(t, "x.rs")
        self.assertEqual([b.linea for b in bl], [1, 2])
        self.assertNotEqual(bl[0].huella, bl[1].huella)

    def test_unsafe_fn_trait_y_extern_no_son_bloques(self):
        t = "unsafe fn f() {}\nunsafe trait T {}\nunsafe extern \"C\" fn g() {}\nunsafe impl Send for X {}\n"
        self.assertEqual(self.clases(t), [("impl", 4, False)])

    def test_safety_encima_aunque_haya_atributos_o_mas_comentario(self):
        t = ("// SAFETY: el puntero es válido.\n// (más explicación)\n#[allow(unused)]\n"
             "let x = unsafe { *p };\n")
        self.assertEqual(self.clases(t), [("bloque", 4, True)])

    def test_safety_separado_por_codigo_o_linea_en_blanco_no_vale(self):
        self.assertEqual(self.clases("// SAFETY: x\nlet a = 1;\nunsafe { f() }\n"), [("bloque", 3, False)])
        self.assertEqual(self.clases("// SAFETY: x\n\nunsafe { f() }\n"), [("bloque", 3, False)])

    def test_safety_dentro_de_una_cadena_no_vale(self):
        self.assertEqual(self.clases('let s = "// SAFETY: x";\nunsafe { f() }\n'), [("bloque", 2, False)])

    def test_huella_ignora_espacios_y_sitio_pero_no_el_contenido(self):
        a = sr.bloques_de("unsafe { f(1) }\n", "x.rs")[0].huella
        b = sr.bloques_de("\n\n    unsafe {\n        f(1)\n    }\n", "y.rs")[0].huella
        c = sr.bloques_de("unsafe { f(2) }\n", "x.rs")[0].huella
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)


class Modulos(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.src = self.tmp / v.NUCLEO

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def escribir(self, rel, texto=""):
        p = self.src / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(texto, encoding="utf-8")

    def test_modulo_padre_rust_2018(self):
        for rel in ("main.rs", "a.rs", "a/b.rs", "c/mod.rs", "c/d.rs", "c/e/mod.rs", "c/e/f.rs"):
            self.escribir(rel)
        P = Path
        self.assertIsNone(sr.modulo_padre(self.src, P("main.rs")))
        self.assertEqual(sr.modulo_padre(self.src, P("a.rs")), P("main.rs"))
        self.assertEqual(sr.modulo_padre(self.src, P("a/b.rs")), P("a.rs"))
        self.assertEqual(sr.modulo_padre(self.src, P("c/mod.rs")), P("main.rs"))
        self.assertEqual(sr.modulo_padre(self.src, P("c/d.rs")), P("c/mod.rs"))
        self.assertEqual(sr.modulo_padre(self.src, P("c/e/mod.rs")), P("c/mod.rs"))
        self.assertEqual(sr.modulo_padre(self.src, P("c/e/f.rs")), P("c/e/mod.rs"))

    def test_nivel_propio_solo_en_la_cabecera(self):
        self.assertEqual(sr.nivel_propio("//! doc\n// nota\n" + DENY + "fn f() {}\n"), "deny")
        self.assertEqual(sr.nivel_propio("#![forbid(clippy::undocumented_unsafe_blocks)]\n"), "deny")
        self.assertEqual(sr.nivel_propio("#![allow(dead_code, clippy::undocumented_unsafe_blocks)]\n"), "allow")
        self.assertIsNone(sr.nivel_propio("fn f() {}\n" + DENY))
        self.assertIsNone(sr.nivel_propio("// " + DENY))

    def test_niveles_efectivos_heredan_del_padre(self):
        self.escribir("main.rs")
        self.escribir("c/mod.rs", DENY)
        self.escribir("c/d.rs")
        self.escribir("c/e/mod.rs", "#![allow(clippy::undocumented_unsafe_blocks)]\n")
        self.escribir("c/e/f.rs")
        self.escribir("g.rs")
        n = sr.niveles_efectivos(self.tmp, v.NUCLEO)
        k = lambda r: (v.NUCLEO / r).as_posix()
        self.assertEqual(n[k("main.rs")], "allow")
        self.assertEqual(n[k("c/mod.rs")], "deny")
        self.assertEqual(n[k("c/d.rs")], "deny")
        self.assertEqual(n[k("c/e/mod.rs")], "allow")
        self.assertEqual(n[k("c/e/f.rs")], "allow")
        self.assertEqual(n[k("g.rs")], "allow")


class Deuda(unittest.TestCase):
    """Árbol sintético: main.rs con deuda (no puede llevar deny), limpio.rs sin ella."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.src = self.tmp / v.NUCLEO
        self.src.mkdir(parents=True)
        (self.tmp / v.DEUDA).parent.mkdir(parents=True)
        self.escribir("main.rs", "fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\nmod limpio;\n")
        self.escribir("limpio.rs", DENY + "// SAFETY: p apunta a un u8 vivo.\nfn g(p: *const u8) -> u8 { unsafe { *p } }\n")
        v.escribir_deuda(self.tmp, v.sin_documentar(self.tmp))

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def escribir(self, rel, texto):
        (self.src / rel).write_text(texto, encoding="utf-8")

    def leer(self, rel):
        return (self.src / rel).read_text(encoding="utf-8")

    def test_arbol_congelado_cumple(self):
        self.assertEqual(sum(v.leer_deuda(self.tmp).values()), 1)
        self.assertEqual(v.comprobar_safety(self.tmp), [])

    def test_bloque_nuevo_sin_safety_falla(self):
        self.escribir("main.rs", self.leer("main.rs") + "fn h(p: *mut u8) {\n    unsafe { *p = 0 }\n}\n")
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1)
        self.assertIn("main.rs:6: bloque unsafe nuevo o modificado", e[0])

    def test_unsafe_impl_nuevo_sin_safety_falla(self):
        self.escribir("main.rs", self.leer("main.rs") + "struct S;\nunsafe impl Sync for S {}\n")
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1)
        self.assertIn("unsafe impl nuevo", e[0])

    def test_bloque_nuevo_con_safety_vale(self):
        self.escribir("main.rs", self.leer("main.rs") + "fn h(p: *mut u8) {\n    // SAFETY: p es nuestro.\n    unsafe { *p = 0 }\n}\n")
        self.assertEqual(v.comprobar_safety(self.tmp), [])

    def test_copiar_un_bloque_de_la_deuda_falla(self):
        self.escribir("main.rs", self.leer("main.rs") + "fn h(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n")
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("nuevo o modificado", e[0])

    def test_modificar_un_bloque_de_la_deuda_falla(self):
        self.escribir("main.rs", self.leer("main.rs").replace("unsafe { *p }", "unsafe { *p.add(1) }"))
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 2, e)
        self.assertIn("main.rs:2: bloque unsafe nuevo o modificado", e[0])
        self.assertIn("ya no son deuda", e[1])

    def test_mover_o_reindentar_un_bloque_de_la_deuda_vale(self):
        self.escribir("main.rs", "\n\n" + self.leer("main.rs").replace("    unsafe { *p }", "        unsafe {\n *p\n }"))
        self.assertEqual(v.comprobar_safety(self.tmp), [])

    def test_documentar_deja_entradas_sobrantes_y_actualizar_las_quita(self):
        self.escribir("main.rs", self.leer("main.rs").replace("    unsafe", "    // SAFETY: p es válido.\n    unsafe"))
        e = v.comprobar_safety(self.tmp)
        self.assertTrue(any("1 entradas ya no son deuda" in x for x in e), e)
        self.assertEqual(v.actualizar_deuda(self.tmp), 0)
        self.assertEqual(sum(v.leer_deuda(self.tmp).values()), 0)
        # main.rs ya no tiene deuda: ahora exige el deny
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("main.rs: módulo sin deuda de // SAFETY: sin #![deny", e[0])
        self.escribir("main.rs", DENY + self.leer("main.rs"))
        self.assertEqual(v.comprobar_safety(self.tmp), [])

    def test_actualizar_nunca_anade(self):
        self.escribir("main.rs", self.leer("main.rs") + "fn h(p: *mut u8) {\n    unsafe { *p = 0 }\n}\n")
        antes = v.leer_deuda(self.tmp)
        self.assertEqual(v.actualizar_deuda(self.tmp), 1)
        self.assertEqual(v.leer_deuda(self.tmp), antes)
        self.assertTrue(v.comprobar_safety(self.tmp))

    def test_sin_lista_todo_es_nuevo(self):
        (self.tmp / v.DEUDA).unlink()
        self.assertEqual(len(v.comprobar_safety(self.tmp)), 1)

    def test_modulo_limpio_sin_deny_falla(self):
        self.escribir("limpio.rs", self.leer("limpio.rs").replace(DENY, ""))
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("limpio.rs: módulo sin deuda", e[0])

    def test_deny_en_modulo_con_deuda_falla(self):
        self.escribir("main.rs", DENY + self.leer("main.rs"))
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("main.rs: #![deny(clippy::undocumented_unsafe_blocks)] en un módulo con deuda", e[0])

    def test_deuda_de_un_hijo_ensucia_al_padre(self):
        (self.src / "limpio").mkdir()
        self.escribir("limpio/hijo.rs", "fn k(p: *const u8) -> u8 { unsafe { *p } }\n")
        self.escribir("limpio.rs", self.leer("limpio.rs") + "mod hijo;\n")
        v.escribir_deuda(self.tmp, v.sin_documentar(self.tmp))
        e = v.comprobar_safety(self.tmp)
        self.assertEqual(len(e), 2, e)
        self.assertTrue(any("limpio.rs: #![deny" in x for x in e), e)
        self.assertTrue(any("limpio/hijo.rs: #![deny" in x for x in e), e)  # heredado del padre


class DeudaReal(unittest.TestCase):
    def test_la_lista_cuadra_con_el_arbol(self):
        base = v.leer_deuda(RAIZ)
        self.assertGreater(sum(base.values()), 0)
        from collections import Counter
        self.assertEqual(Counter(b.huella for b in v.sin_documentar(RAIZ)), base)

    def test_clippy_safety_existe_y_solo_activa_ese_lint(self):
        s = (RAIZ / "scripts" / "clippy_safety.py").read_text(encoding="utf-8")
        self.assertIn('"-A", "clippy::all"', s)
        self.assertIn("clippy_safety.py", (RAIZ / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
