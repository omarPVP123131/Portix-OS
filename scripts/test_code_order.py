#!/usr/bin/env python3
"""Pruebas de scripts/code_order.py (T-260): nombres en inglés y ficheros de 800 líneas como mucho."""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import code_order as co  # noqa: E402

GLOSSARY = """# Glosario

## Términos

| Español | Inglés | Notas |
|---|---|---|
| pantalla | screen | |
| recuperación | recovery | |

## Palabras permitidas

- Ensamblador: `sal`, `popa`.

## Identificadores permitidos

- `DosDateTime`: fecha de FAT.
"""


def make_tree(files: dict[str, str], lexicon: str = "proceso\ntabla\nleer\nhijo\nde\nfin\nsal\n") -> Path:
    root = Path(tempfile.mkdtemp(prefix="code_order_"))
    (root / "scripts").mkdir()
    (root / "docs").mkdir()
    (root / co.LEXICON_FILE).write_text("# léxico\n" + lexicon, encoding="utf-8")
    (root / co.GLOSSARY_FILE).write_text(GLOSSARY, encoding="utf-8")
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return root


class Words(unittest.TestCase):
    def test_snake_and_camel_case_split(self):
        self.assertEqual(co.words_of("tabla_de_procesos"), ["tabla", "de", "procesos"])
        self.assertEqual(co.words_of("TablaDeProcesos2"), ["tabla", "de", "procesos"])
        self.assertEqual(co.words_of("HTTPServidor"), ["http", "servidor"])
        self.assertEqual(co.words_of("MAX_PROCESOS"), ["max", "procesos"])
        self.assertEqual(co.words_of("señal_pendiente"), ["señal", "pendiente"])

    def test_accent_or_enye_is_spanish_without_lexicon(self):
        lexicon = co.Lexicon(set(), set())
        self.assertTrue(lexicon.is_spanish("tamaño"))
        self.assertTrue(lexicon.is_spanish("función_lista"))
        self.assertFalse(lexicon.is_spanish("process_table"))

    def test_glossary_terms_count_and_allowed_words_do_not(self):
        root = make_tree({})
        lexicon = co.load_lexicon(root)
        self.assertTrue(lexicon.is_spanish("ceder_pantalla"))
        self.assertTrue(lexicon.is_spanish("modo_recuperacion"), "el término sin tilde también cuenta")
        self.assertFalse(lexicon.is_spanish("sal"), "permitida: es una instrucción")
        self.assertFalse(lexicon.is_spanish("DosDateTime"), "identificador permitido entero")
        self.assertTrue(lexicon.is_spanish("leer_bloque"))

    def test_real_lexicon_knows_common_terms_and_spares_english(self):
        lexicon = co.load_lexicon()
        for name in ("proceso_actual", "escritorio", "liberar_marco", "TablaDeProcesos", "tamano",
                     "funcion", "consola_texto", "es_hijo"):
            self.assertTrue(lexicon.is_spanish(name), name)
        for name in ("process_table", "read_block", "release_frame", "SOL_SOCKET", "error", "total",
                     "normal", "final", "cargo_toml", "buffer_length", "is_child", "sal", "popa"):
            self.assertFalse(lexicon.is_spanish(name), name)


class Stripping(unittest.TestCase):
    def names(self, filename: str, source: str) -> list[str]:
        return [name for _, name in co.identifiers(Path(filename), source)]

    def test_rust_comments_strings_and_lifetimes_do_not_count(self):
        source = ('fn read<\'a>(x: &\'a str) { let r = r#"tabla "fin""#; let c = \'ñ\';\n'
                  '/* proceso /* hijo */ tabla */ let s = "leer \\" fin"; // proceso\n'
                  'let b = b"ruta"; let q = b\'x\'; next_block() }\n')
        names = self.names("a.rs", source)
        self.assertEqual(names, ["read", "x", "str", "r", "c", "s", "b", "q", "next_block"])

    def test_number_literals_do_not_count(self):
        # T-267: `0x2de92c6f` (una constante de SHA-256) no es el nombre `x2de92c6f`.
        names = self.names("a.rs", "const K: [u32; 2] = [0x2de92c6f, 0xC0DE]; let n = 1u32 + 2e5 + 0b1010;\n")
        self.assertEqual(names, ["K", "u32", "n"])

    def test_rust_lines_keep_their_numbers(self):
        source = '/* uno\ndos */\nlet "a\nb";\nfn proceso() {}\n'
        self.assertEqual(co.identifiers(Path("a.rs"), source)[-1], (5, "proceso"))

    def test_python_comments_strings_and_docstrings_do_not_count(self):
        source = 'def read(path):\n    """Lee la tabla."""\n    # proceso\n    return f"{path} fin"\n'
        self.assertEqual(set(self.names("a.py", source)), {"read", "path"})

    def test_c_and_asm(self):
        self.assertEqual(self.names("a.c", '/* tabla */ int read_block(void) { return "fin"[0]; } // hijo\n'),
                         ["read_block"])
        self.assertEqual(self.names("a.asm", 'leer_disco: mov ax, 1 ; proceso\n db "tabla", 0\n'),
                         ["leer_disco", "mov", "ax", "db"])

    def test_nasm_include_files_count_like_asm(self):
        """Los trozos `.inc` que se meten con `%include` (T-262) se miran como el `.asm`."""
        self.assertIn(".inc", co.EXTENSIONS)
        self.assertEqual(self.names("a.inc", '.sin_punto: inc word [rd_lecturas] ; fin\n'),
                         ["sin_punto", "inc", "word", "rd_lecturas"])

    def test_cpp_and_java_count_like_c(self):
        """T-271: las sondas de C++ y Java de `guest_probes/` también se miran, sin comentarios ni cadenas."""
        self.assertIn(".cpp", co.EXTENSIONS)
        self.assertIn(".java", co.EXTENSIONS)
        self.assertEqual(self.names("a.cpp", 'static int fallos = 0; // tabla\nauto s = "hijo";\n'),
                         ["fallos", "s"])
        self.assertEqual(self.names("A.java", '/* proceso */ long suma = 0; String t = "fin";\n'),
                         ["suma", "String", "t"])

    def test_shell_counts_only_defined_names(self):
        source = ('# proceso\nleer_tabla() { local hijo=1; RUTA=x; echo "fin de proceso"; }\n'
                  'for fichero in a b; do cp origen destino; done\n')
        self.assertEqual(self.names("a.sh", source), ["leer_tabla", "hijo", "RUTA", "fichero"])

    def test_shell_indented_and_after_then(self):
        """T-285: las asignaciones sangradas y las de detrás de `then`, `do` o `else` también cuentan."""
        source = ('if x; then\n  hijo=1\nfi\nif y; then RUTA=2; else fin=3; fi\n'
                  'for i in 1; do tabla+=x; done\n[ -n "$a" ] && lista=4\necho "proceso=1"\n')
        self.assertEqual(self.names("a.sh", source), ["hijo", "RUTA", "fin", "i", "tabla", "lista"])

    def test_workflow_names(self):
        """T-285: de un flujo de la CI cuentan los ids de trabajos y pasos, las claves de env, matrix,
        outputs e inputs, las salidas de los pasos, el shell de los run y el Python de sus heredocs;
        no los nombres que se muestran (name:) ni las claves de GitHub."""
        self.assertIn(".yml", co.EXTENSIONS)
        self.assertIn(".github/workflows", co.ZONES)
        source = (
            "on:\n  workflow_dispatch:\n    inputs:\n      etiqueta:\n        type: string\n"
            "env:\n  COMPLETA: x\n"
            "jobs:\n  imagenes:\n    name: Construir imágenes\n    runs-on: ubuntu\n"
            "    strategy:\n      matrix:\n        trozo: [a, b]\n"
            "    steps:\n      - name: Paso\n        id: paquete\n        env:\n          SALIDA: 1\n"
            "        run: |\n          # proceso\n          if x; then\n            CANDIDATO=\"v1\"\n          fi\n"
            "          echo \"dir=x\" >> \"$GITHUB_OUTPUT\"\n"
            "          python3 - <<'PY'\n          cuerpo = 1\n          PY\n"
            "      - run: echo ${{ steps.paquete.outputs.dir }} ${{ matrix.trozo }}\n"
            "  sin-base:\n    needs: imagenes\n    runs-on: ubuntu\n")
        names = self.names("build.yml", source)
        for name in ("etiqueta", "COMPLETA", "imagenes", "trozo", "paquete", "SALIDA", "CANDIDATO", "dir",
                     "cuerpo", "sin_base"):
            self.assertIn(name, names)
        for name in ("Construir", "proceso", "runs_on", "steps", "strategy", "ubuntu", "needs"):
            self.assertNotIn(name, names)


class Check(unittest.TestCase):
    def frozen_tree(self, files: dict[str, str]) -> Path:
        root = make_tree(files)
        names, sizes = co.frozen_debt(co.scan(root))
        co.write_names_debt(names, root)
        co.write_size_debt(sizes, root)
        return root

    def run_check(self, root: Path) -> list[str]:
        return co.problems(co.scan(root), co.read_names_debt(root), co.read_size_debt(root))

    def test_frozen_tree_passes(self):
        root = self.frozen_tree({"kernel/a.rs": "fn leer_tabla() {}\n"})
        self.assertEqual(self.run_check(root), [])
        self.assertIn("kernel/a.rs: leer_tabla", (root / co.NAMES_DEBT_FILE).read_text(encoding="utf-8"))

    def test_new_spanish_identifier_fails_with_file_and_line(self):
        root = self.frozen_tree({"kernel/a.rs": "fn leer_tabla() {}\n"})
        (root / "kernel/a.rs").write_text("fn leer_tabla() {}\nfn fin_de_proceso() {}\n", encoding="utf-8")
        failures = self.run_check(root)
        self.assertEqual(len(failures), 1)
        self.assertIn("kernel/a.rs:2", failures[0])
        self.assertIn("`fin_de_proceso`", failures[0])

    def test_new_file_with_spanish_name_fails(self):
        root = self.frozen_tree({"kernel/a.rs": "fn read() {}\n"})
        (root / "userland/b.py").parent.mkdir(parents=True)
        (root / "userland/b.py").write_text("def leer():\n    pass\n", encoding="utf-8")
        self.assertIn("`leer`", " ".join(self.run_check(root)))

    def test_calling_a_frozen_name_from_another_file_passes(self):
        root = self.frozen_tree({"kernel/a.rs": "pub fn leer_tabla() {}\n", "kernel/b.rs": "fn run() {}\n"})
        (root / "kernel/b.rs").write_text("fn run() { crate::a::leer_tabla(); }\n", encoding="utf-8")
        self.assertEqual(self.run_check(root), [])

    def test_english_and_spanish_comments_pass(self):
        root = self.frozen_tree({})
        (root / "kernel").mkdir()
        (root / "kernel/c.rs").write_text('// Lee la tabla de procesos.\nfn read_table() { log("fin"); }\n',
                                          encoding="utf-8")
        self.assertEqual(self.run_check(root), [])

    def test_file_over_800_lines_fails_and_frozen_file_cannot_grow(self):
        root = self.frozen_tree({"kernel/big.rs": "fn x() {}\n" * 900})
        self.assertEqual(self.run_check(root), [])
        self.assertIn("900 kernel/big.rs", (root / co.SIZE_DEBT_FILE).read_text(encoding="utf-8"))
        (root / "kernel/big.rs").write_text("fn x() {}\n" * 901, encoding="utf-8")
        self.assertIn("no puede crecer", " ".join(self.run_check(root)))
        (root / "kernel/new.rs").write_text("fn y() {}\n" * 801, encoding="utf-8")
        self.assertIn("kernel/new.rs: 801 líneas", " ".join(self.run_check(root)))

    def test_shrinking_is_allowed_and_update_only_removes(self):
        root = self.frozen_tree({"kernel/big.rs": "fn leer() {}\n" * 900, "kernel/a.rs": "fn hijo() {}\n"})
        (root / "kernel/big.rs").write_text("fn read() {}\n" * 850, encoding="utf-8")
        (root / "kernel/a.rs").write_text("fn hijo() {}\nfn tabla() {}\n", encoding="utf-8")
        result = co.scan(root)
        names_debt, size_debt = co.read_names_debt(root), co.read_size_debt(root)
        self.assertEqual(co.stale_debt(result, names_debt, size_debt), 2)
        names, sizes = co.reduced_debt(result, names_debt, size_debt)
        self.assertEqual(sizes, {"kernel/big.rs": 850})
        self.assertNotIn("kernel/big.rs", {rel for rel, found in names.items() if found})
        self.assertEqual(names["kernel/a.rs"], {"hijo"}, "--update-debt no añade lo nuevo (`tabla`)")

    def test_update_moves_a_frozen_name_with_its_code(self):
        root = self.frozen_tree({"kernel/big.rs": "fn leer_tabla() {}\nfn hijo() {}\n", "kernel/c.rs": "fn run() {}\n"})
        (root / "kernel/big.rs").write_text("fn hijo() {}\n", encoding="utf-8")
        (root / "kernel/big").mkdir()
        (root / "kernel/big/table.rs").write_text("fn leer_tabla() {}\nfn tabla() {}\n", encoding="utf-8")
        result = co.scan(root)
        names, _ = co.reduced_debt(result, co.read_names_debt(root), co.read_size_debt(root))
        self.assertEqual(names["kernel/big.rs"], {"hijo"})
        self.assertEqual(names["kernel/big/table.rs"], {"leer_tabla"}, "el nombre movido sigue congelado; `tabla` no")
        co.write_names_debt(names, root)
        self.assertEqual([f for f in self.run_check(root) if "leer_tabla" in f], [])
        self.assertIn("`tabla`", " ".join(self.run_check(root)))

    def file_check(self, root: Path) -> list[str]:
        return co.problems(co.scan(root), co.read_names_debt(root), co.read_size_debt(root),
                           co.read_file_names_debt(root))

    def test_spanish_file_and_directory_names_are_found(self):
        lexicon = co.Lexicon({"tabla", "proceso", "leer"}, {"util"})
        self.assertEqual(co.spanish_path_words("kernel/src/tabla/read.rs", lexicon), ["tabla"])
        self.assertEqual(co.spanish_path_words("scripts/leer-proceso.sh", lexicon), ["leer", "proceso"])
        self.assertEqual(co.spanish_path_words("kernel/src/util/fmt.rs", lexicon), [], "palabra permitida")
        self.assertEqual(co.spanish_path_words("scripts/sonda_t1_reintentos.py", lexicon), ["reintentos"],
                         "palabras de FILE_NAME_WORDS")
        self.assertEqual(co.spanish_path_words("scripts/process_table.py", lexicon), [])

    def test_new_spanish_file_name_fails_and_frozen_one_passes(self):
        root = self.frozen_tree({"kernel/tabla.rs": "fn read() {}\n"})
        co.write_file_names_debt(co.scan(root).paths, root)
        self.assertEqual(self.file_check(root), [])
        (root / "kernel/hijo.rs").write_text("fn read() {}\n", encoding="utf-8")
        failures = self.file_check(root)
        self.assertEqual(len(failures), 1)
        self.assertIn("kernel/hijo.rs: nombre de fichero en español (hijo)", failures[0])

    def test_renaming_to_another_spanish_name_fails(self):
        root = self.frozen_tree({"kernel/tabla.rs": "fn read() {}\n"})
        co.write_file_names_debt(co.scan(root).paths, root)
        (root / "kernel/tabla.rs").rename(root / "kernel/proceso.rs")
        self.assertIn("kernel/proceso.rs", " ".join(self.file_check(root)))
        (root / "kernel/proceso.rs").rename(root / "kernel/table.rs")
        self.assertEqual(self.file_check(root), [], "el nombre en inglés pasa; la entrada vieja solo sobra")

    def test_legacy_and_skipped_dirs_do_not_count(self):
        root = self.frozen_tree({})
        for rel in ("legacy/x.c", "kernel/target/y.rs", "docs/z.py"):
            (root / rel).parent.mkdir(parents=True, exist_ok=True)
            (root / rel).write_text("int leer_tabla;\n", encoding="utf-8")
        self.assertEqual(self.run_check(root), [])


class Repository(unittest.TestCase):
    def test_repository_is_in_order(self):
        """El árbol real pasa: lo que había está congelado y no ha entrado nada nuevo."""
        result = co.scan()
        self.assertEqual(co.problems(result, co.read_names_debt(), co.read_size_debt(),
                                     co.read_file_names_debt()), [])

    def test_check_repo_runs_it(self):
        text = (co.ROOT / "scripts/check_repo.py").read_text(encoding="utf-8")
        self.assertIn("scripts/code_order.py", text)

    def test_glossary_has_the_rfc_terms(self):
        spanish, _, _ = co.glossary_terms()
        for term in ("proceso", "pantalla", "escritorio", "consola", "recuperacion"):
            self.assertIn(term, spanish)


class MachineMarkers(unittest.TestCase):
    """T-289: el comprobador también mira lo que lee una máquina."""

    LEXICON = ("sonda\nsin\nbase\nbanco\ninicio\nciclos\nlectura\nserie\nsuite\ncompleta\nimagenes\n"
               "captura\nbloque\ntabla\nproceso\nleer\nhijo\nsal\npestana\nsolapa\nventana\nteclado\n"
               "marcos\ncontador\nesperado\n")

    def scan_one(self, text: str, rel: str = "scripts/demo.py"):
        root = make_tree({rel: text}, lexicon=self.LEXICON)
        path = root / rel
        return co.spanish_markers(path, co.load_lexicon(root), text)

    def test_series_banner_in_spanish_fails(self):
        found = self.scan_one('println!("[SONDA-SIN-BASE] arranque");\n')
        self.assertEqual(found, {"[SONDA-SIN-BASE]": 1})

    def test_banner_in_english_passes(self):
        self.assertEqual(self.scan_one('println!("[PROBE-READY] boot");\n'), {})

    def test_machine_marker_without_brackets_fails(self):
        found = self.scan_one('println!("BANCO-INICIO version=1");\n')
        self.assertEqual(found, {"BANCO-INICIO": 1})

    def test_snake_case_key_fails_and_english_key_passes(self):
        self.assertEqual(self.scan_one('r = {"ciclos_lectura": 3}\n'), {"ciclos_lectura": 1})
        self.assertEqual(self.scan_one('r = {"read_cycles": 3}\n'), {})

    def test_bare_snake_key_fails(self):
        found = self.scan_one('write!(s, "marcos_free {} tabla_procesos {}", a, b);\n')
        self.assertEqual(found, {"marcos_free": 1, "tabla_procesos": 1})

    def test_declared_identifiers_are_not_markers(self):
        root = make_tree({"kernel/a.rs": 'fn tabla_procesos() {}\n'}, lexicon=self.LEXICON)
        path = root / "kernel/a.rs"
        lexicon = co.load_lexicon(root)
        names = co.spanish_identifiers(path, lexicon)
        self.assertEqual(co.spanish_markers(path, lexicon, identifiers=set(names)), {})

    def test_screen_text_and_comments_stay_in_spanish(self):
        text = ('// [CIERRE RED] comentario\n'
                'println!("[MODIFICADO]");  // texto de pantalla\n'
                'Uso: seq [PRIMERO] [PASO]\n')
        self.assertEqual(self.scan_one(text), {})

    def test_commit_mark_and_artifacts_fail(self):
        found = self.scan_one('FULL: contains "[suite completa]"\nname: portix-os-imagenes-${sha}\n',
                              rel="scripts/demo.yml")
        self.assertIn("[suite completa]", found)
        self.assertIn("portix-os-imagenes", found)
        self.assertEqual(self.scan_one('FULL: contains "[full suite]"\nname: portix-os-images-${sha}\n',
                                       rel="scripts/demo.yml"), {})

    def test_standard_names_are_not_spanish(self):
        self.assertEqual(self.scan_one('x = "FIN-WAIT-2"; y = "CRC-32";\n'), {})
        self.assertEqual(self.scan_one('let a = sockaddr_in { sin_addr, sin_family, sin_port, sin_zero };\n'), {})
        self.assertEqual(self.scan_one('let s = siginfo { ssi_signo, ssi_code, ssi_addr };\n'), {})


if __name__ == "__main__":
    unittest.main()
