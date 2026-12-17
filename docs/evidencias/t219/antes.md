# T-219 · ANTES del cambio

Árbol de `168e56e`, 2026-12-15.

## El nightly no estaba fijado

La CI instalaba «el nightly de hoy» en cada job, y `build.py` y `clippy_safety.py` compilaban con
`+nightly`, que además ignora cualquier `rust-toolchain.toml`. El único fichero de toolchain, el del
núcleo, también decía `nightly`:

```
$ cat kernel/rust-toolchain.toml
[toolchain]
channel = "nightly"
components = ["rust-src"]
targets = []
$ ls rust-toolchain.toml
ls: cannot access 'rust-toolchain.toml': No such file or directory
$ grep -n "toolchain install\|+nightly" .github/actions/preparar/action.yml
78:        rustup toolchain install nightly --profile minimal --component rust-src --component clippy
79:        rustc +nightly -V
80:        cargo +nightly -V
81:        echo "version=$(rustc +nightly -V | sha256sum | cut -c1-16)" >> "$GITHUB_OUTPUT"
87:        find "$(rustc +nightly --print sysroot)/lib/rustlib/src" -exec touch -h -d @946684800 {} +
$ grep -n "+nightly" scripts/build.py scripts/clippy_safety.py scripts/test_t033_exit_contract_host.py
scripts/build.py:1221:    run(["cargo","+nightly","build","--release",
scripts/build.py:1278:    run(["cargo","+nightly","build","--release",
scripts/build.py:1384:        cargo, "+nightly", "build", "--release", "--workspace",
scripts/build.py:1756:            cargo, "+nightly", "rustc", "--release",
scripts/clippy_safety.py:38:    orden = ["cargo", "+nightly", "clippy", "--release",
scripts/test_t033_exit_contract_host.py:58:    subprocess.run([compiler, "+nightly", "--edition=2021", "--test", str(rust), "-o", str(binary)], check=True)
```

Con `#![deny(warnings)]` en el núcleo (T-096) y en el cargador UEFI (T-218), un lint nuevo de un
nightly posterior rompería el build sin que cambie el código. Ya estaba avisado en
[`t096/despues.md`](../t096/despues.md).

## Qué nightly se usaba

El del sandbox, el mismo que publicaba ese día el canal `nightly`:

```
$ rustc +nightly -V
rustc 1.102.0-nightly (995a63205 2026-12-14)
$ curl -s https://static.rust-lang.org/dist/channel-rust-nightly.toml | grep -A1 '^\[pkg.rustc\]' | grep version
version = "1.102.0-nightly (995a63205 2026-12-14)"
$ curl -s https://static.rust-lang.org/dist/2026-12-15/channel-rust-nightly.toml | grep -A1 '^\[pkg.rustc\]' | grep version
version = "1.102.0-nightly (995a63205 2026-12-14)"
```

Es `nightly-2026-12-15`, con `clippy`, `rust-src` y `rustfmt` disponibles en el manifiesto de esa
fecha. La run 49659670482 (tag `v2.2.0-alpha.2`), que certificó 3175/3175/0, corrió ese mismo día.
El nightly exacto que usó solo sale en el log del job, que exige permisos de administrador.
