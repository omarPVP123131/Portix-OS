# T-288 · Lo que quedaba en español en la frontera de ABI

RFC-0026 (decisión del 2026-12-22). Lo pidió el usuario: «¿por qué todavía hay palabras en español como
vigilar o estricto? Dijimos que solo inglés».

## 1. Por qué quedaban

T-282 pasó al inglés los valores de `/etc/portix/abi` y `/proc/sys/portix/abi`. Desde entonces el núcleo
solo acepta `watch` y `strict` (`kernel/src/syscall/abi_gate.rs`), y con otro valor avisa «modo
desconocido». Pero ese cambio solo tocó el código. Quedaron tres cosas:

| Qué | Dónde | Por qué no lo vio nadie |
|---|---|---|
| Los modos llamados `vigilar` y `estricto` | `TICKETS.md` (T-058, T-283), `PLAN_MAESTRO.md`, RFC-0005, RFC-0012, evidencias de T-058 y T-283, parte sin publicar del CHANGELOG | Es documentación. `code_order.py` solo mira identificadores y nombres de fichero |
| La clave `AbiCruces:` de `/proc/<pid>/status` | `procfs/content.rs`, la leía `abi-portix border` | Es una cadena, no un identificador |
| El rótulo `[T058-FRONTERA-PASS]` y las líneas `[T058] vigilar:`/`[T058] estricto:` | `abi-portix/src/border.rs`, `border_check.py`, `audit/banners.json` | Se dejaron a propósito en T-282 («describen el comportamiento») |

El resultado era incoherente. Quien leyera el plan y escribiera `vigilar` en `/etc/portix/abi` recibiría
un aviso de modo desconocido.

## 2. Qué cambia

- **Documentos vivos:** `watch` y `strict` en el plan, en las RFC 0005 y 0012, en las evidencias de T-058
  y T-283 y en la parte sin publicar del CHANGELOG.
  - Se quedan como estaban las entradas que describen el cambio de nombre (T-282, «estaban en español»).
  - También se quedan los registros de la serie de T-058 (bloque de código, de `e5ba5ad`): son lo que
    salió entonces. Una nota al principio de esa evidencia lo explica.
- **`/proc/<pid>/status`:** `AbiCrossings:` en vez de `AbiCruces:`. El único lector era la sonda. El
  Monitor de `portix-wm` solo lee `Abi:`.
- **La sonda (`abi-portix border`):** imprime `[T058] watch: …`, `[T058] strict: …`,
  `[T058-BORDER-PASS]` y `[T058-BORDER-FAIL]`. `border_check.py` espera `[T058-BORDER-PASS]`, sus
  etiquetas nombran los modos en inglés y `audit/banners.json` registra el rótulo nuevo.
- **Para que no vuelva:** `scripts/test_t288_abi_names_host.py` hace cuatro comprobaciones:
  - el núcleo solo acepta `watch` y `strict`;
  - ningún documento vivo nombra `vigilar` o `estricto` fuera de bloques de código y de las entradas del
    cambio de nombre;
  - la parte sin publicar del CHANGELOG tampoco;
  - `AbiCruces` y `T058-FRONTERA-` no están en `kernel/`, `userland/` ni `scripts/`.
- **Los textos de pantalla y los documentos siguen en español**, como se decidió el 2026-12-21. Por
  ejemplo, la sección «Frontera» de `/proc/abi` y los avisos `[ABI] aviso: … (modo strict)`.

El número de comprobaciones no cambia (`ESPERADAS` 3305).

## 3. Lo que sigue (T-289)

Con `scripts/spanish_words.txt` salen **146 rótulos** de la serie con palabras en español, de 831 en
`kernel/`, `userland/`, `scripts/` y `.github/`. Por ejemplo `[SILICIO-PASS]`, `[T059-AZAR-PASS]`,
`[TUBERIA-FALLO]` y `[T4948-SONDA]` (36 rótulos `[T4xxx-SONDA]`/`[T5xxx-SONDA]`).

T-289 se ocupa de ellos y de tres cosas más que también lee una máquina:

- la marca `[suite completa]` de los commits, que lee `build.yml`;
- los artefactos `portix-os-imagenes-*` y `portix-os-fuente-*`;
- las claves `ext2_ciclos_*`.

Además amplía `code_order.py` para que mire los rótulos entre corchetes y las claves.

## 4. Prueba

- En el anfitrión: `scripts/test_t288_abi_names_host.py` (4 pruebas) y `check_repo.py` en verde (928 pruebas del anfitrión).
- En la CI, con la suite completa: run 50992488839 sobre `c0befb8`, **3305/3305/0** (`ESPERADAS` 3305, sin cambios), todos los jobs en verde y la release publicada. La comprobación de T-058 de la suite pasa con los nombres nuevos (`[T058-BORDER-PASS]`, `AbiCrossings:`).

T-288 hecho.
