#!/usr/bin/env python3
"""T-059: pruebas en el anfitrión del ChaCha20 del CSPRNG del núcleo.

Compila `kernel/src/util/chacha20.rs` (el mismo fichero que usa `util/random.rs`) con un arnés de
`#[test]`:

- la función de bloque da los vectores de la RFC 8439 (§2.3.2 y A.1, con clave cero y con
  contador 1);
- el generador con borrado de clave cambia de clave en cada petición, no repite salida y con la
  misma semilla sale lo mismo (es determinista: lo impredecible es la semilla);
- la resiembra mezcla la entropía nueva sin perder la clave vieja;
- una prueba de bits a ojo: en 64 KiB salen entre un 49 % y un 51 % de unos;
- y lo que decide `scripts/random_check.py` con las líneas de la serie.
"""
from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]
CHACHA = RAIZ / "kernel/src/util/chacha20.rs"

PRUEBAS = r'''
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}", x)).collect() }

#[test]
fn vector_rfc8439_2_3_2() {
    let mut key = [0u32; 8];
    for (i, w) in key.iter_mut().enumerate() {
        let b = 4 * i as u32;
        *w = u32::from_le_bytes([b as u8, (b + 1) as u8, (b + 2) as u8, (b + 3) as u8]);
    }
    let nonce = [0x0900_0000u32, 0x4a00_0000, 0];
    assert_eq!(hex(&block(&key, 1, &nonce)),
        "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4e\
         d2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
}

#[test]
fn vector_rfc8439_a1_clave_cero() {
    assert_eq!(hex(&block(&[0; 8], 0, &[0; 3])),
        "76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7\
         da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586");
    assert_eq!(hex(&block(&[0; 8], 1, &[0; 3])),
        "9f07e7be5551387a98ba977c732d080dcb0f29a048e3656912c6533e32ee7aed\
         29b721769ce64e43d57133b074d839d531ed1f28510afb45ace10a1f4b794d6f");
}

#[test]
fn borra_la_clave_y_no_repite() {
    let mut g = KeyErasingGenerator::empty();
    g.seed(&[1, 2, 3, 4, 5, 6, 7, 8], &[9, 10, 11]);
    let mut a = [0u8; 100];
    let mut b = [0u8; 100];
    g.fill(&mut a, 0);
    g.fill(&mut b, 0);
    assert_ne!(a, b, "dos peticiones seguidas no pueden dar lo mismo");
    assert_ne!(&a[..36], &[0u8; 36][..]);
    assert_eq!(g.requests(), 2);
    let mut h = KeyErasingGenerator::empty();
    h.seed(&[1, 2, 3, 4, 5, 6, 7, 8], &[9, 10, 11]);
    let mut c = [0u8; 100];
    h.fill(&mut c, 0);
    assert_eq!(a, c, "misma semilla, misma salida");
    let mut d = [0u8; 100];
    h.fill(&mut d, 1);
    assert_ne!(b, d, "el TSC del momento entra en el nonce");
    let mut other = KeyErasingGenerator::empty();
    other.seed(&[1, 2, 3, 4, 5, 6, 7, 9], &[9, 10, 11]);
    let mut e = [0u8; 100];
    other.fill(&mut e, 0);
    assert_ne!(a, e, "un bit de semilla cambia toda la salida");
}

#[test]
fn resiembra_mezcla() {
    let mut a = KeyErasingGenerator::empty();
    let mut b = KeyErasingGenerator::empty();
    a.seed(&[7; 8], &[1, 2, 3]);
    b.seed(&[7; 8], &[1, 2, 3]);
    b.reseed(&[0; 8], &[1, 2, 3]);
    let (mut x, mut y) = ([0u8; 64], [0u8; 64]);
    a.fill(&mut x, 0);
    b.fill(&mut y, 0);
    assert_ne!(x, y, "resembrar cambia la clave aunque la entropía nueva sea cero");
    assert_eq!(b.requests(), 1, "la resiembra pone a cero la cuenta de peticiones");
}

#[test]
fn proporcion_de_unos() {
    let mut g = KeyErasingGenerator::empty();
    g.seed(&[0xdead_beef; 8], &[0; 3]);
    let mut buf = [0u8; 256];
    let mut unos = 0u64;
    for _ in 0..256 {
        g.fill(&mut buf, 0);
        unos += buf.iter().map(|b| b.count_ones() as u64).sum::<u64>();
    }
    let total = 256 * 256 * 8;
    assert!(unos * 100 > total * 49 && unos * 100 < total * 51, "unos={} de {}", unos, total);
}
'''

PRUEBAS_RUST = ["vector_rfc8439_2_3_2", "vector_rfc8439_a1_clave_cero", "borra_la_clave_y_no_repite",
                "resiembra_mezcla", "proporcion_de_unos"]


def arnes() -> str:
    ruta = str(CHACHA.resolve()).replace("\\", "/")
    return f'#![allow(dead_code)]\n#[path = "{ruta}"]\nmod chacha20;\nuse chacha20::*;\n' + PRUEBAS


class KernelChaCha20(unittest.TestCase):
    def test_cada_prueba_esta_en_la_lista(self):
        self.assertEqual(sorted(re.findall(r"#\[test\]\nfn (\w+)", PRUEBAS)), sorted(PRUEBAS_RUST))

    def test_kernel_chacha20(self):
        salida = rust_anfitrion.correr(self, "t059_chacha20_host", arnes())
        self.assertIn(f"test result: ok. {len(PRUEBAS_RUST)} passed", salida)


class SuiteChecks(unittest.TestCase):
    """Lo que `random_check.py` decide con las líneas de la serie."""

    def test_expected_source(self):
        import random_check
        self.assertEqual(random_check.expected_source(True, True), "RDSEED")
        self.assertEqual(random_check.expected_source(True, False), "RDRAND")
        self.assertEqual(random_check.expected_source(False, False), "solo jitter")

    def test_at_random(self):
        import random_check
        log = ("[T059] AT_RANDOM=%s pid=7 via=create\n[T059] AT_RANDOM=%s pid=8 via=execve\n"
               "[T059] AT_RANDOM=%s pid=9 via=create\n[T059] AT_RANDOM=%s pid=10 via=execve\n")
        good = random_check.AT_RANDOM_RE.findall(log % ("1" * 32, "2" * 32, "3" * 32, "4" * 32))
        self.assertTrue(random_check.at_random_ok(good))
        repeated = random_check.AT_RANDOM_RE.findall(log % ("1" * 32, "2" * 32, "1" * 32, "4" * 32))
        self.assertFalse(random_check.at_random_ok(repeated), "dos procesos con el mismo AT_RANDOM")
        self.assertFalse(random_check.at_random_ok(good[:3]), "falta un proceso")
        no_execve = [(h, "create") for h, _ in good]
        self.assertFalse(random_check.at_random_ok(no_execve), "ninguno pasó por execve")
        seed_line = "[T-059] CSPRNG sembrado con RDSEED + jitter del TSC; ChaCha20 con borrado de clave"
        self.assertEqual(random_check.SEED_RE.search(seed_line).group(1), "RDSEED")


if __name__ == "__main__":
    unittest.main()
