# T-283 · Frontera de ABI en `strict`

Criterio (`docs/plan/TICKETS.md`, T-283): con la suite completa en `watch`, `/proc/abi` no debe
mostrar cruces de ningún programa fuera de la sonda de la frontera. Después el modo de partida pasa
a `strict`, la sonda sigue probando los dos modos y la suite completa pasa igual, con el mismo
`ESPERADAS`. La decisión la tomó el agente por delegación del usuario (RFC-0005, 2026-12-21: «tú
decide 058»).

## 1. Cómo se miden los cruces

`scripts/abi_crossings.py` (parte 1, `c5d0c34`) lee el serie de cada trozo de la suite. Lista los
avisos `[ABI] aviso:` cuyo pid no está en la línea `[T058] pids` de la misma pasada, es decir, los
cruces que no hace la sonda. Saca uno por programa, con su personalidad, la puerta y los números
que abrieron el cruce. El paso «Cruces de la frontera de ABI» de cada trozo los publica como
anotaciones. Un aviso sale una sola vez por proceso, así que el número de la anotación es el de la
primera llamada que cruzó.

## 2. Punto de partida: run 50960824901 (`c5d0c34`, todo en `watch`)

Suite completa 3305/3305/0. Cruces fuera de la sonda:

| Trozo | Programa | Procesos | Números | Qué era |
|---|---|---|---|---|
| ecosystem | `test_posix` | 3 | 61, 4, 60 | wait4, stat y exit de Linux desde el nativo (T-207, 4969, 4933) |
| ecosystem | `portix_tst` | 2 | 56 | `test_posix` renombrado por su TEST 2139 (`PR_SET_NAME`): clone de Linux |
| ring3 | `abi-linux` | 7 | 39, 117, 59 | un binario nativo que probaba la ABI de Linux por `syscall` |
| ring3 | `/bin/abi-linux` | 2 | 39 | el mismo, lanzado con la ruta |
| ring3 | `vdso-check` | 3 | 228, 203 | ídem, para el vDSO |

`portix-bench` (`scale`, `syscall`, `meta`) y el estrés de `portix-fuzz` también cruzaban, pero no
corren en la suite: lo hacen en el perfil KVM y en el fuzzer.

## 3. Cambios (parte 2, `0a8e9bc`)

Cada programa de prueba llama sólo por la puerta de su personalidad:

- **`userland/crates/linux-rt`** (nuevo). Es el runtime de los programas de Linux: `_start`,
  llamadas por `syscall`, `println!` sobre el fd 1, el pánico y `memset`/`memcmp`/`strlen`, sin
  montículo. `abi-linux`, `vdso-check` y `linux-bench` se escriben sobre él. La build les quita la
  nota «Portix» al copiarlos (`LINUX_BINS` en `scripts/builder/userland.py`,
  `portix_note.without_note`), así que el núcleo los trata como binarios de Linux. `objdump` no
  encuentra ningún `int $0x80` en los tres.
- **`abi-portix`** (nuevo, nativo). Tiene `border`, la sonda de la frontera, y `privileged`. Antes
  eran subórdenes de `abi-linux`: la sonda tiene que ser nativa para cruzar a propósito.
- **`abi-linux posix N`**. Hace las llamadas de Linux de las TEST 2661–2665 y 2677–2680 y el `stat`
  de la 4969, con la ruta dentro de la página 1 de un mapeo que no se ha tocado. Imprime líneas
  `clave=valor`. test_posix lo lanza con `linux_probe` (`helpers/linux_probes.rs`: tubería, fork y
  `execve`), lee las claves y decide con las mismas condiciones y los mismos rótulos. Una clave que
  falta vale `i64::MIN` y la prueba falla. El detector de pruebas tautológicas
  (`builder/preflight.py`) cuenta `linux_probe(` como llamada real.
- **ABI nativa: 355 `CLONE`, 356 `WAIT4` y 357 `EXIT_THREAD`**, con los argumentos de Linux. Pasan
  de 355 a 358 constantes; `docs/ABI_SYSCALLS.md` está regenerado. En portix-rt son `sys_clone`
  (como fork, sin pila nueva), `clone_thread` (con pila nueva: `entry` viaja en r9, que `int 0x80`
  conserva), `sys_wait4` y `sys_exit_thread`. Con ellas crean y esperan sus hilos test_posix (los
  ayudantes de T-207, la 2840 con `CLONE_SETTLS`, la 4933 y el reparto de CPU) y el estrés de
  portix-fuzz. `clock_getres` va por la nativa (71). Para los ids ≥ 0 la 229 de Linux llama a la
  misma `sys_clock_getres` (`syscall/linux/table.rs`), así que la 4938 E ve lo mismo.
- **`linux-bench`** (nuevo, Linux) se queda con `scale` (y `munmap`/`fork`), `syscall` y `meta`
  de portix-bench, con las mismas salidas. `kvm_profile.py` los lanza ahí. En el nativo, cada
  llamada además pasaba por `crossing()`, que hace un `fetch_add` en un contador global compartido
  por las dos CPU. Eso falsea justo lo que mide `[ESCALA]`. La cifra `nativa=` de `[SYSCALL]`
  desaparece: desde un proceso de Linux sería un cruce, y la misma medida está en `[BENCH 1/3]`
  de portix-bench. Si se pide uno de esos modos a portix-bench, ahora remite a `linux-bench`.
- **portix-fuzz.** El andamiaje del estrés va por la nativa: los hilos, `SIG_IGN`, el informe de
  la ronda y el primer mapeo de la región. Las llamadas del plan cruzan a la tabla de Linux a
  propósito, que es lo que se quiere fuzzear. Por eso `fuzz_syscalls.py` pone la frontera en
  `watch` antes del estrés (`ABI_WATCH_COMMAND`; la VM arranca con `-snapshot`).

Antes de subir se probó en local (TCG, dos CPU, `--only POSIX,Ring-3`): 0 cruces fuera de la
sonda. Las únicas dos comprobaciones que fallaron dependen de secciones que `--only` no ejecuta
(TIND por debugfs y el almacén de paquetes).

## 4. Suite completa en `watch`: run 50967343396 (`0a8e9bc`)

- 3305/3305/0 (`ESPERADAS` 3305). Los 13 jobs que corrieron salieron verdes al primer intento; la
  suite rápida por trozos se omite como siempre.
- **Ningún trozo publica la anotación «frontera»**: 0 cruces fuera de la sonda en base, ecosystem,
  languages, python-java, ring3 y rust-threads.
- El fuzzer de syscalls también salió verde.

Con eso se cumple la primera mitad del criterio.

## 5. `strict` por defecto (parte 3, `4c1e416`)

- `abi_gate.rs`: `MODE` empieza en `MODE_STRICT`. `/etc/portix/abi` y `/proc/sys/portix/abi`
  siguen aceptando `watch`.
- La sonda (`abi-portix border`) no cambia. Prueba `watch` y `strict` y deja el modo que había.
  `border_check.py` espera ahora `strict` en `/proc/abi` al acabar (la etiqueta de esa comprobación
  lo dice), y su prueba del anfitrión rechaza `watch`.
- El paso «Cruces de la frontera de ABI» de cada trozo usa `--strict`: si cruza algún programa,
  falla el paso, además de la prueba que reciba el `ENOSYS`.

Antes de subir se probó en local (TCG, `--only POSIX,Ring-3,Terminal`, `strict` por defecto): 0
cruces fuera de la sonda. Las tres comprobaciones T-058 pasan, y `/proc/abi` vuelve a `strict` con
2 cruces por puerta, 1 de ellos rechazado. Fallaron las mismas dos comprobaciones dependientes del
apartado 3.

Suite completa en `strict`: run 50985959091 (`4c1e416`): 3305/3305/0 (`ESPERADAS` 3305). Los 13 jobs que corrieron salieron verdes
al primer intento, y ningún trozo publica la anotación «frontera» (con `--strict`, un cruce habría fallado el paso).
Las tres comprobaciones T-058 pasan. Se cumple el criterio: T-283 hecho.

## 6. Lo que queda fuera

- El estrés de portix-fuzz cruza a propósito y necesita `watch`. `fuzz_syscalls.py` lo pide.
- La sonda del ecosistema gráfico (`[sonda gui]`) no corre en cada push. No se ha visto en `strict`.
  Si un programa suyo cruzara, recibiría `ENOSYS` y lo diría el aviso `[ABI]` de su serie.
