# T-219 · DESPUÉS del cambio

Árbol de T-219, nightly `nightly-2026-12-15`, 2026-11-28. Antes: [`antes.md`](antes.md).

## Fijado, con una sola fuente

```
$ cat rust-toolchain.toml | grep -v "^#"
[toolchain]
channel = "nightly-2026-12-15"
components = ["rust-src", "clippy", "rustfmt"]
profile = "minimal"
$ python3 scripts/toolchain.py
nightly-2026-12-15
$ python3 scripts/toolchain.py --comprobar
[PASS] Nightly fijado: nightly-2026-12-15 en rust-toolchain.toml, y nada pide otro
$ ls kernel/rust-toolchain.toml
ls: cannot access 'kernel/rust-toolchain.toml': No such file or directory
$ (cd kernel && rustup show active-toolchain)
nightly-2026-12-15-x86_64-unknown-linux-gnu (overridden by '/home/user/Portix-OS/rust-toolchain.toml')
$ cd scripts && python3 -m unittest test_toolchain
Ran 23 tests in 0.080s

OK
```

## El comprobador encuentra todo lo que pedía otro nightly

El árbol anterior (`168e56e`) con solo `rust-toolchain.toml` y `scripts/toolchain.py` añadidos, en
un `git worktree` aparte: los 18 sitios que pedían `nightly` sin fecha y el segundo fichero de
toolchain.

```
$ python3 scripts/toolchain.py --comprobar
[FAIL] kernel/rust-toolchain.toml: segundo fichero de toolchain; la fuente única es el de la raíz
[FAIL] .github/actions/preparar/action.yml:78: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] .github/actions/preparar/action.yml:79: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] .github/actions/preparar/action.yml:80: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] .github/actions/preparar/action.yml:81: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] .github/actions/preparar/action.yml:87: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/build.py:1221: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/build.py:1278: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/build.py:1384: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/build.py:1756: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/clippy_safety.py:31: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/clippy_safety.py:34: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/clippy_safety.py:38: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/test_t033_exit_contract_host.py:58: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/entorno.sh:8: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/entorno.sh:20: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/rust-setup.sh:5: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
[FAIL] scripts/rust-setup.sh:17: pide `nightly` sin fecha; usa scripts/toolchain.py (nightly-2026-12-15)
rc=1
```

## Build, clippy y suite con el nightly fijado

```
$ grep -a "Compiling core v0.0.0" /var/tmp/log_rapida219.txt | head -1
   Compiling core v0.0.0 (/opt/rustup/toolchains/nightly-2026-12-15-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core)

$ python3 scripts/clippy_safety.py
[CLIPPY] cargo +nightly-2026-12-15 clippy --release -Z build-std=core,alloc -Z json-target-spec --target /home/user/Portix-OS/kernel/x86_64-portix.json --message-format=short -- -A clippy::all
[PASS] clippy: los módulos sin deuda de // SAFETY: siguen sin ella
```

Suite rápida local: 2810/2811, el mismo resultado que antes del cambio. El fallo, TEST 2772, solo
sale en local (T-233).

## CI

Run [49675492342](https://github.com/omarPVP123131/Portix-OS/actions/runs/49675492342) (`4da3542`):
«Comprobaciones del repositorio» en verde, con el paso nuevo `--comprobar-push` sobre el propio
commit (que añade `rust-toolchain.toml`). Anotaciones de la acción `preparar` y de la certificación:

```
nightly-2026-12-15: rustc 1.102.0-nightly (995a63205 2026-12-14)
CERTIFICA: la unión de los trozos equivale a la suite completa
  TOTAL: 3175 | PASSED: 3175 | FAILED: 0  (esperadas: 3175)
```
