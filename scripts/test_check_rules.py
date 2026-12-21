"""Pruebas de scripts/check_rules.py (RFC-0024): reglas de código comprobables."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import safety_rust as sr  # noqa: E402
import check_rules as v  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


class VerifyWarnings(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        for src, _ in v.CRATES:
            shutil.copytree(ROOT / src, self.tmp / src)
        (self.tmp / v.DEBT).parent.mkdir(parents=True)
        shutil.copy(ROOT / v.DEBT, self.tmp / v.DEBT)

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def change(self, rel, old, new):
        p = self.tmp / rel
        s = p.read_text(encoding="utf-8")
        self.assertIn(old, s)
        p.write_text(s.replace(old, new, 1), encoding="utf-8")

    def test_tree_real_meets(self):
        self.assertEqual(v.check(self.tmp), [])

    def test_without_deny_warnings_fails(self):
        self.change(v.MAIN, "#![deny(warnings)]\n", "")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("no lleva #![deny(warnings)]", errors[0])

    def test_deny_commented_no_count(self):
        self.change(v.MAIN, "#![deny(warnings)]", "// #![deny(warnings)]")
        self.assertTrue(any("no lleva" in e for e in v.check(self.tmp)))

    def test_deny_after_of_code_no_is_of_crate(self):
        self.change(v.MAIN, "#![deny(warnings)]\n", "")
        p = self.tmp / v.MAIN
        p.write_text(p.read_text(encoding="utf-8") + "\n#![deny(warnings)]\n", encoding="utf-8")
        self.assertTrue(any("no lleva" in e for e in v.check(self.tmp)))

    def test_deny_in_list_count(self):
        self.change(v.MAIN, "#![deny(warnings)]", "#![deny(unsafe_op_in_unsafe_fn, warnings)]")
        self.assertEqual(v.check(self.tmp), [])

    def test_allow_warnings_in_module_fails(self):
        rel = v.KERNEL / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text("#![allow(warnings)]\n" + p.read_text(encoding="utf-8"), encoding="utf-8")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("ab_slot.rs:1", errors[0])

    def test_allow_of_warning_concrete_is_valid(self):
        rel = v.KERNEL / "drivers" / "storage" / "ab_slot.rs"
        p = self.tmp / rel
        p.write_text(p.read_text(encoding="utf-8") + "\n#[allow(unused_variables)]\nfn x() {}\n", encoding="utf-8")
        self.assertEqual(v.check(self.tmp), [])

    def test_loader_without_deny_warnings_fails(self):
        self.change(v.LOADER / "main.rs", "#![deny(warnings)]\n", "")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("boot/efi/src/main.rs no lleva", errors[0])
        self.assertIn("T-218", errors[0])

    def test_allow_warnings_in_loader_fails(self):
        p = self.tmp / v.LOADER / "main.rs"
        p.write_text(p.read_text(encoding="utf-8") + "\n#[allow(warnings)]\nfn x() {}\n", encoding="utf-8")
        errors = v.check(self.tmp)
        self.assertEqual(len(errors), 1)
        self.assertIn("boot/efi/src/main.rs:", errors[0])



# ── Regla 7 (T-214): // SAFETY: en los bloques unsafe ─────────────────────────────────────

DENY = "#![deny(clippy::undocumented_unsafe_blocks)]\n"


class Lexicon(unittest.TestCase):
    def classes(self, text):
        return [(b.klass, b.line, b.documented) for b in sr.blocks_of(text, "x.rs")]

    def test_blank_out_keeps_length_and_lines(self):
        t = 'let a = "uno\ndos"; // c\n/* x\n y */ fn f() {}\n'
        c = sr.blank_out(t)
        self.assertEqual(len(c), len(t))
        self.assertEqual(c.count("\n"), t.count("\n"))
        self.assertIn("fn f() {}", c)

    def test_unsafe_in_strings_characters_and_comments_no_count(self):
        t = ('let a = "unsafe { x }"; let e = "\\"unsafe {"; let r = r#"unsafe { "q" }"#;\n'
             'let b = br"unsafe {"; let c = \'{\'; let d = \'\\\'\';\n'
             '// unsafe { x }\n/* unsafe { /* anidado */ unsafe { } */\n')
        self.assertEqual(self.classes(t), [])

    def test_lifetimes_and_labels_no_open_characters(self):
        t = "fn f<'a>(x: &'a u8) -> u8 {\n    'bucle: loop { break 'bucle; }\n    unsafe { *x }\n}\n"
        self.assertEqual(self.classes(t), [("bloque", 3, False)])

    def test_braces_in_strings_inside_of_block(self):
        t = 'unsafe { f("}") }\nunsafe { g(\'}\') }\n'
        bl = sr.blocks_of(t, "x.rs")
        self.assertEqual([b.line for b in bl], [1, 2])
        self.assertNotEqual(bl[0].fingerprint, bl[1].fingerprint)

    def test_unsafe_fn_trait_and_extern_no_are_blocks(self):
        t = "unsafe fn f() {}\nunsafe trait T {}\nunsafe extern \"C\" fn g() {}\nunsafe impl Send for X {}\n"
        self.assertEqual(self.classes(t), [("impl", 4, False)])

    def test_safety_on_top_although_there_is_attributes_or_more_comment(self):
        t = ("// SAFETY: el puntero es válido.\n// (más explicación)\n#[allow(unused)]\n"
             "let x = unsafe { *p };\n")
        self.assertEqual(self.classes(t), [("bloque", 4, True)])

    def test_safety_separate_by_code_or_line_in_blank_no_is_valid(self):
        self.assertEqual(self.classes("// SAFETY: x\nlet a = 1;\nunsafe { f() }\n"), [("bloque", 3, False)])
        self.assertEqual(self.classes("// SAFETY: x\n\nunsafe { f() }\n"), [("bloque", 3, False)])

    def test_safety_inside_of_string_no_is_valid(self):
        self.assertEqual(self.classes('let s = "// SAFETY: x";\nunsafe { f() }\n'), [("bloque", 2, False)])

    def test_fingerprint_ignores_spaces_and_place_but_no_content(self):
        a = sr.blocks_of("unsafe { f(1) }\n", "x.rs")[0].fingerprint
        b = sr.blocks_of("\n\n    unsafe {\n        f(1)\n    }\n", "y.rs")[0].fingerprint
        c = sr.blocks_of("unsafe { f(2) }\n", "x.rs")[0].fingerprint
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)


class Modules(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.src = self.tmp / v.KERNEL

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def write(self, rel, text=""):
        p = self.src / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def test_module_parent_rust_2018(self):
        for rel in ("main.rs", "a.rs", "a/b.rs", "c/mod.rs", "c/d.rs", "c/e/mod.rs", "c/e/f.rs"):
            self.write(rel)
        P = Path
        self.assertIsNone(sr.module_parent(self.src, P("main.rs")))
        self.assertEqual(sr.module_parent(self.src, P("a.rs")), P("main.rs"))
        self.assertEqual(sr.module_parent(self.src, P("a/b.rs")), P("a.rs"))
        self.assertEqual(sr.module_parent(self.src, P("c/mod.rs")), P("main.rs"))
        self.assertEqual(sr.module_parent(self.src, P("c/d.rs")), P("c/mod.rs"))
        self.assertEqual(sr.module_parent(self.src, P("c/e/mod.rs")), P("c/mod.rs"))
        self.assertEqual(sr.module_parent(self.src, P("c/e/f.rs")), P("c/e/mod.rs"))

    def test_level_own_only_in_header(self):
        self.assertEqual(sr.own_level("//! doc\n// nota\n" + DENY + "fn f() {}\n"), "deny")
        self.assertEqual(sr.own_level("#![forbid(clippy::undocumented_unsafe_blocks)]\n"), "deny")
        self.assertEqual(sr.own_level("#![allow(dead_code, clippy::undocumented_unsafe_blocks)]\n"), "allow")
        self.assertIsNone(sr.own_level("fn f() {}\n" + DENY))
        self.assertIsNone(sr.own_level("// " + DENY))

    def test_levels_effective_inherit_of_parent(self):
        self.write("main.rs")
        self.write("c/mod.rs", DENY)
        self.write("c/d.rs")
        self.write("c/e/mod.rs", "#![allow(clippy::undocumented_unsafe_blocks)]\n")
        self.write("c/e/f.rs")
        self.write("g.rs")
        n = sr.effective_levels(self.tmp, v.KERNEL)
        k = lambda r: (v.KERNEL / r).as_posix()
        self.assertEqual(n[k("main.rs")], "allow")
        self.assertEqual(n[k("c/mod.rs")], "deny")
        self.assertEqual(n[k("c/d.rs")], "deny")
        self.assertEqual(n[k("c/e/mod.rs")], "allow")
        self.assertEqual(n[k("c/e/f.rs")], "allow")
        self.assertEqual(n[k("g.rs")], "allow")


class Debt(unittest.TestCase):
    """Árbol sintético: main.rs con deuda (no puede llevar deny), limpio.rs sin ella."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.src = self.tmp / v.KERNEL
        self.src.mkdir(parents=True)
        (self.tmp / v.DEBT).parent.mkdir(parents=True)
        self.write("main.rs", "fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\nmod limpio;\n")
        self.write("limpio.rs", DENY + "// SAFETY: p apunta a un u8 vivo.\nfn g(p: *const u8) -> u8 { unsafe { *p } }\n")
        v.write_debt(self.tmp, v.without_document(self.tmp))

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def write(self, rel, text):
        (self.src / rel).write_text(text, encoding="utf-8")

    def read(self, rel):
        return (self.src / rel).read_text(encoding="utf-8")

    def test_tree_frozen_meets(self):
        self.assertEqual(sum(v.read_debt(self.tmp).values()), 1)
        self.assertEqual(v.check_safety(self.tmp), [])

    def test_block_new_without_safety_fails(self):
        self.write("main.rs", self.read("main.rs") + "fn h(p: *mut u8) {\n    unsafe { *p = 0 }\n}\n")
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1)
        self.assertIn("main.rs:6: bloque unsafe nuevo o modificado", e[0])

    def test_unsafe_impl_new_without_safety_fails(self):
        self.write("main.rs", self.read("main.rs") + "struct S;\nunsafe impl Sync for S {}\n")
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1)
        self.assertIn("unsafe impl nuevo", e[0])

    def test_block_new_with_safety_is_valid(self):
        self.write("main.rs", self.read("main.rs") + "fn h(p: *mut u8) {\n    // SAFETY: p es nuestro.\n    unsafe { *p = 0 }\n}\n")
        self.assertEqual(v.check_safety(self.tmp), [])

    def test_copy_block_of_debt_fails(self):
        self.write("main.rs", self.read("main.rs") + "fn h(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n")
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("nuevo o modificado", e[0])

    def test_modify_block_of_debt_fails(self):
        self.write("main.rs", self.read("main.rs").replace("unsafe { *p }", "unsafe { *p.add(1) }"))
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 2, e)
        self.assertIn("main.rs:2: bloque unsafe nuevo o modificado", e[0])
        self.assertIn("ya no son deuda", e[1])

    def test_move_or_reindent_block_of_debt_is_valid(self):
        self.write("main.rs", "\n\n" + self.read("main.rs").replace("    unsafe { *p }", "        unsafe {\n *p\n }"))
        self.assertEqual(v.check_safety(self.tmp), [])

    def test_document_leaves_entries_leftover_and_update_removes(self):
        self.write("main.rs", self.read("main.rs").replace("    unsafe", "    // SAFETY: p es válido.\n    unsafe"))
        e = v.check_safety(self.tmp)
        self.assertTrue(any("1 entradas ya no son deuda" in x for x in e), e)
        self.assertEqual(v.update_debt(self.tmp), 0)
        self.assertEqual(sum(v.read_debt(self.tmp).values()), 0)
        # main.rs ya no tiene deuda: ahora exige el deny
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("main.rs: módulo sin deuda de // SAFETY: sin #![deny", e[0])
        self.write("main.rs", DENY + self.read("main.rs"))
        self.assertEqual(v.check_safety(self.tmp), [])

    def test_update_never_adds(self):
        self.write("main.rs", self.read("main.rs") + "fn h(p: *mut u8) {\n    unsafe { *p = 0 }\n}\n")
        before = v.read_debt(self.tmp)
        self.assertEqual(v.update_debt(self.tmp), 1)
        self.assertEqual(v.read_debt(self.tmp), before)
        self.assertTrue(v.check_safety(self.tmp))

    def test_without_list_all_is_new(self):
        (self.tmp / v.DEBT).unlink()
        self.assertEqual(len(v.check_safety(self.tmp)), 1)

    def test_module_clean_without_deny_fails(self):
        self.write("limpio.rs", self.read("limpio.rs").replace(DENY, ""))
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("limpio.rs: módulo sin deuda", e[0])

    def test_deny_in_module_with_debt_fails(self):
        self.write("main.rs", DENY + self.read("main.rs"))
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 1, e)
        self.assertIn("main.rs: #![deny(clippy::undocumented_unsafe_blocks)] en un módulo con deuda", e[0])

    def test_debt_of_child_dirties_to_parent(self):
        (self.src / "limpio").mkdir()
        self.write("limpio/hijo.rs", "fn k(p: *const u8) -> u8 { unsafe { *p } }\n")
        self.write("limpio.rs", self.read("limpio.rs") + "mod hijo;\n")
        v.write_debt(self.tmp, v.without_document(self.tmp))
        e = v.check_safety(self.tmp)
        self.assertEqual(len(e), 2, e)
        self.assertTrue(any("limpio.rs: #![deny" in x for x in e), e)
        self.assertTrue(any("limpio/hijo.rs: #![deny" in x for x in e), e)  # heredado del padre


class RealDebt(unittest.TestCase):
    def test_list_adds_up_with_tree(self):
        base = v.read_debt(ROOT)
        self.assertGreater(sum(base.values()), 0)
        from collections import Counter
        self.assertEqual(Counter(b.fingerprint for b in v.without_document(ROOT)), base)

    def test_clippy_safety_exists_and_only_active_that_lint(self):
        s = (ROOT / "scripts" / "clippy_safety.py").read_text(encoding="utf-8")
        self.assertIn('"-A", "clippy::all"', s)
        self.assertIn("clippy_safety.py", (ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
