# Verificación local del mantenimiento — 2026-11-02

Este informe registra únicamente resultados observados en este Workspace. Los archivos de `build/` son artefactos locales ignorados por Git; su presencia aquí no equivale a publicar evidencia en el repositorio ni a ejecutar el workflow remoto de GitHub Actions.

## Identidad y entorno

- Rama local: `fix/clean-build-ci-docs`; base: `90bd225`.
- Rust/Cargo: `1.101.0-nightly` (`3e92e1a2d`, 2026-11-01).
- NASM 2.16.03, QEMU 10.0.13, Python 3.13.16, `mke2fs` 1.47.2 y OpenSSL 3.5.7.
- La build histórica 3844/3844 se ejecutó en `/home/user/portix-clean-check`, un worktree separado creado desde la base y al que se aplicaron exactamente los cambios del árbol activo. Antes de construir se compararon **943 archivos fuente**, sin diferencias; el worktree no contenía un `build/` previo.
- El kernel histórico incluye tanto la corrección de propiedad en `process_exit` como la corrección de la métrica de barridos en `wake_blocked`.
- La certificación posterior T-021/T-022 usó `/var/tmp/portix-builds/t022-final`, copia nueva del árbol sin `.git/`, `build/` ni `target/`; sus artefactos y registros permanecieron fuera del Workspace.
- La certificación T-023 usó `/var/tmp/portix-builds/t023-final`, otra copia nueva sin `.git/`, `build/` ni `target/`; sus registros quedaron en `/var/tmp/portix-artifacts/`.

## Resultados comprobados

| Comprobación | Resultado observado |
|---|---|
| **Build limpia posterior T-021 + T-022** | **PASS**, código 0 en **185,1 s**; BIOS/dual, UEFI y Ventoy generados desde una copia sin `build/` ni `target/`. |
| **Suite headless posterior T-021 + T-022** | **TOTAL: 3851; PASSED: 3851; FAILED: 0**, código de salida 0. Incluye 2 aserciones T-021 y 5 T-022; 1940 pendientes explícitos fuera del cómputo. |
| Smoke UEFI/OVMF de esa misma build | **4/4 PASS**: entrada EFI, mitad superior, escritorio y AP 1 en línea. |
| **Build limpia final T-023** | **PASS**, código 0 en **149 s**; BIOS/dual `8d1d4932…`, UEFI `7fe52b20…` y kernel `e6ed0eda…`. |
| **Suite headless final T-023** | **TOTAL: 3857; PASSED: 3857; FAILED: 0**, código 0. Incluye 5 aserciones T-022, 6 T-023 y la comprobación T-014b de la JVM; 1940 pendientes fuera del cómputo. |
| Sonda final T-023 y smoke UEFI/OVMF | **8/8** y **4/4 PASS** sobre las imágenes finales; 160 líneas en arranque + `ls`. |
| `python3 scripts/check_repo.py` | **PASS** más reciente: 286 pruebas de anfitrión, `OK (skipped=4)`; auditoría de 4 913 bloques con 0 tautologías, 0 aceptaciones de error genérico y 0 ramas de fallo ausentes; 2 972 `OK` y 1 941 pendientes; changelog, enlaces e imágenes Markdown locales correctos. |
| `PORTIX_REQUIRE_EVIDENCE=1 python3 -m unittest discover -s scripts -p 'test_*.py'` | Control negativo esperado: código 1 y exactamente 4 errores `FileNotFoundError` por registros históricos no incluidos. No se contabiliza como una pasada verde. |
| Build limpia: `python3 scripts/build.py --no-run --no-vm --no-iso` | **PASS** en 145,6 s; kernel de 3 322 928 B; imágenes raw/dual, UEFI y simulación Ventoy generadas sin reutilizar el `build/` anterior. |
| Suite headless sobre la build con el arreglo de hilos, anterior a la corrección de T-028 | **TOTAL: 3844; PASSED: 3842; FAILED: 2**. T-005b y «Zero Kernel Panics, Faults & Double-Frees» pasaron. Los dos fallos fueron T-028 (`peor_hueco=u64::MAX`) y T-026 (hueco de 597 399 µs). |
| **Suite headless histórica, anterior a T-021/T-022** | **TOTAL: 3844; PASSED: 3844; FAILED: 0**, código de salida 0. T-005b, T-028 y T-026 pasaron; hay 1940 pendientes explícitos fuera del cómputo. |
| Sonda T-005b con el kernel final | **PASS**: arranque e `init`; `rustc --version`; compilación y enlace; ejecución del binario con la salida T005B esperada; retorno de consola tras cada orden; allocator sin `double-free`; sin excepción no recuperada. |
| T-015/T-028 con el kernel final | Sección dirigida **15/15 PASS** (peor hueco 2 ticks) y sección dentro de la suite final **PASS** (peor hueco **4 ticks**, cero >20 en la sección y `huecos>100=0`). |
| Arranque BIOS | La sonda T-028 arrancó la imagen final con 2/2 CPUs, raíz ext2, red e `init`; el verificador interno de ext2 y `e2fsck` pasaron. La suite completa usó la build inmediatamente anterior, ya con el arreglo de hilos. |
| Arranque UEFI/OVMF de la imagen final | **PASS**: 2/2 CPUs, framebuffer, red e `init` en Ring 3; sin `double-free` ni marcadores críticos comprobados por la sonda. |
| Captura del escritorio | `public/img/portix-current.png`, 1024×768, procedente del smoke BIOS anterior a estos dos últimos arreglos e inspeccionada visualmente. |

Las cuatro omisiones normales corresponden a pruebas de registros históricos ausentes. El modo estricto demuestra que no se convierten silenciosamente en éxitos. Algunas líneas `[FAIL]` dentro de la salida de las pruebas unitarias son casos negativos que los propios tests esperan; el veredicto agregado es `OK`.

El ejecutor `--solo` devuelve código 1 deliberadamente. Su resumen para T-015/T-028 fue 24/27 porque tres verificaciones de cierre dependen de huellas de secciones omitidas. El resultado utilizado aquí es únicamente el **15/15 de la sección activa**, no una suite completa ni una certificación.

## Huellas de la build posterior T-021 + T-022

```text
b0a1db61cd90803a46b738189598ada5e9dbb5e9db311af512bba51c0dd9f92a  build/kernel.bin
bbdb1bfa5e88906185644aa53cf0131f22b479f20de6d6305bdca1c4033967e6  build/dist/portix.img
bbdb1bfa5e88906185644aa53cf0131f22b479f20de6d6305bdca1c4033967e6  build/dist/portix-dual.img
57517ef892830da3121fdad17a05c8eb5e94a7a0f009d532af5b9a613dd774a0  build/dist/portix-uefi.img
e09fda492083fc9650f0f2c9f1fb6cf8c53d93a8d95fb9fd59a3882572b927a5  userland/target/x86_64-userland/release/sh
```

Huellas de los registros externos: build `09398ca1ed214cc7937b800996df387cfa367bc7fee1467686560a655dae6124`,
suite `ef9ba791612cccd1187099a8d514c2e23e21b15bd0356ca735656bc1a65d24df`, comprobaciones de anfitrión
`473bc490cef40cdcedb2f67f2e0b81a2cd71a81926e81c9583171cabf0071d07` y smoke UEFI
`aaef688a26064be6d486c0f6fb743062f3898af57088f11ce79b7e38f64f1de2`.

## Huellas de la build histórica 3844/3844

```text
397caa646f18dfdc6d6d0a3e49696e60cab9ff9a9a4796a122dad91b551859ea  build/kernel.bin
784d29765fbe6b4409d2d2be21d75ac280bfc909117e07c42d4fcf3e4860dd8c  build/dist/portix.img
784d29765fbe6b4409d2d2be21d75ac280bfc909117e07c42d4fcf3e4860dd8c  build/dist/portix-dual.img
59c86fb9995e3bdc1040ce03a1c8960d0e021745b061f642212bfeb3647dd834  build/dist/portix-uefi.img
d69feb6ad00e4b75df686db48fc45559649fccfb37dd7f57df0c73ebf93b22e4  public/img/portix-current.png
```

Comprobación local:

```bash
sha256sum -c build/final-sha256.txt
```

## Diagnóstico y corrección de la salida de hilos

La primera suite intentada quedó invalidada como medición por un salto de varias horas del reloj del anfitrión. La siguiente sí reprodujo un fallo genuino en T-005b: tras el `#PF` de `rustc`, la consola dejó de responder y las comprobaciones posteriores fallaron en cascada. Esa pasada se detuvo sin `TOTAL:`; sus fallas posteriores no se contabilizaron como regresiones independientes.

La imagen posterior al fallo se preservó. La sonda original mostró un `double-free` del allocator y, en una invocación posterior, una página de entrada sin mapear. La causa fue que `process_exit` borraba `es_hilo` y luego devolvía ese campo ya borrado: un hilo podía entrar en la limpieza del líder y liberar recursos compartidos del espacio de direcciones. La corrección guarda `es_hilo_val` antes de limpiar la entrada.

Para aislarla se copió el disco preservado y se inyectaron únicamente stage2 y el kernel, conservando MBR y rootfs instalado. Los bytes inyectados y la invariancia del MBR se verificaron. El sondeo definitivo sigue el PID principal de `rustc`, no el de sus hilos, y no trata como fatal un `#PF` de COW que el núcleo resolvió correctamente.

En la suite completa final, la instalación de Rust tardó 922,1 s; la compilación y el enlace tardaron 100,1 s; el binario creó un hilo e hizo `join`, la consola continuó y la nueva comprobación de ausencia de `double-free` pasó. La sonda aislada también pasó con el mismo kernel final descrito en las huellas anteriores.

## T-028 y T-026: distinción de los dos fallos de la suite

El primer fallo de la suite 3842/3844 mostró `peor_hueco=18446744073709551615` con `huecos>100=0`. En SMP, `wake_blocked` leía `ticks()` antes de adquirir la tabla de procesos. Otra CPU podía completar un barrido con una hora más reciente; el primer hilo calculaba entonces `antiguo - reciente` mediante `wrapping_sub`, obtenía `u64::MAX` y contaminaba el máximo para el resto de la sesión.

La corrección toma la hora después de adquirir la tabla, usa `checked_sub` para no convertir una anomalía de orden en un hueco gigante y actualiza el último barrido con `fetch_max`. La sección dirigida sobre la build final pasó 15/15 y midió un peor hueco de 2 ticks; dentro de la suite final también pasó, con peor hueco de 4 ticks. Una tentativa anterior de la sonda se descartó porque mezcló la CA del servidor HTTPS de una build distinta; la repetición coherente usó ejecutor, certificados e imagen sincronizados.

El segundo fallo de la pasada anterior fue T-026 tras la JVM: `peor_hueco_us=597399`, `dentro_if0=1`. En la suite final esa comprobación pasó con `peor_hueco_us=44628`, también con `dentro_if0=1`. No se hizo un cambio específico destinado a T-026: el resultado demuestra que esta ejecución quedó bajo el umbral, no que la variabilidad de latencia haya quedado eliminada.

La repetición integral de la build final terminó con código 0 y **3844/3844, 0 fallos**. Los **1940 pendientes** del ejecutor permanecen fuera del cómputo y se enumeran en su propio resumen; no se convierten en pruebas superadas.

## T-021: control de espacio de `pkg` (cambio posterior a la suite 3844/3844)

La build dirigida corregida terminó en 140,5 s con una raíz ext2 deliberadamente reducida a 256 MiB para la sonda; el kernel quedó en 3 326 376 B. Esa reducción sólo pertenece a la sonda y no sustituye la build limpia normal.

- `statvfs` y `fstatvfs` ya obtienen `(libres, totales, bloque)` de `fs.espacio()`; las antiguas cifras fijas no podían detectar una raíz llena.
- Debian usa `Installed-Size` × 1024 y Alpine usa `I:`. El presupuesto suma paquetes + instalación + 1 MiB con `checked_add`, antes de crear la caché o llamar a `curl`. La limpieza de cada paquete y la ausencia final de `.deb`/`.apk` son obligatorias.
- Tres pruebas Rust de aritmética: **3/3**, cubriendo suma y margen, rechazo por un byte/redondeo del mensaje y desbordamientos.
- Control A/B con el mismo `hello_2.10-5_amd64.deb` real (53 228 B, SHA-256 `4536aabbb75ec21ffe161099ee4b97274945770bdb0682e25ec322421211ca5e`): la imagen anterior no tiene preflight y entra en descarga; la corregida tiene `preflight=true` y `download_attempt=false`.
- La raíz quedó con **278 528 bytes libres antes y después** del rechazo. Tras retirar el relleno, la instalación terminó y `cache_clean=true`. Resultado de la sonda: **PASS**.
- La sonda permanente es `scripts/sonda_t021_espacio.py` y exige que sus artefactos estén fuera del repositorio. La suite principal comprueba la instalación glibc normal y ambas cachés; el caso de raíz llena permanece en la sonda para no escribir casi 2 GiB en cada CI.
- La build limpia normal, con raíz ext2 de **2048 MiB**, terminó en **168,4 s**. Una repetición integral quedó invalidada por un salto de aproximadamente **28 minutos** del reloj civil del anfitrión frente al reloj monotónico; no se contabiliza. Los 50 plazos y tiempos de duración del ejecutor usan ahora `time.monotonic()`.
- La suite posterior sobre la build limpia combinada T-021/T-022 terminó con **3851/3851, 0 fallos**. Las aserciones `cache sin .apk despues de instalar el plan Alpine` y `cache sin .deb despues de instalar todo el plan` pasaron; T-021 queda cerrado en este alcance QEMU.

## T-022: líneas y argumentos sin truncamiento (sonda A/B, build limpia y suite final)

- Se corrigieron los tres recortes independientes: consola de 255 bytes, shell interactivo de 255 bytes y argumentos de 127 bytes. La consola y el shell aceptan 4096 bytes con almacenamiento dinámico y rechazo explícito del exceso; `argv` y la ruta conservan todos sus bytes.
- La lectura interactiva por lotes de 256 bytes preserva CR/LF y `type-ahead`. El `/bin/sh` de la sonda tiene SHA-256 `e09fda492083fc9650f0f2c9f1fb6cf8c53d93a8d95fb9fd59a3882572b927a5`, modo 0755 y contenido idéntico al binario compilado.
- Sonda `after` sobre la imagen `da765100c86dcf89991ecbd8302f54baa758c8607c3bc3a2887900f8eeb3dcca`: **5/5, código 0**. Consola + `sh -c` y shell interactivo devolvieron `56084283 1001` para 1000 bytes + LF; las líneas de 4100 bytes fueron rechazadas sin «comando no encontrado» y el shell siguió operativo. `e2fsck -fn` pasó.
- Control `before` sobre `e9a170bf96bfd499bf0712652d6deb1a7576f8394adfd148d71287a5e1892d93`: **código 2 esperado**, cuatro condiciones de integridad/rechazo fallidas y sólo `interactivo_recupera_tras_rechazo=true`. La entrada se pausó y el serie se drenó durante la escritura para no confundir el truncamiento con pérdida del newline en el antiguo ring de 255 bytes.
- Una build global previa llegó a compilar kernel y userland, pero el anfitrión llenó su disco durante la creación de imágenes; no se cuenta como build completada. La primera sonda usó inyección verificada del shell en la partición ext2.
- Build limpia completa posterior: **185,1 s, código 0**, sin inyección manual. BIOS y dual tienen SHA-256 `bbdb1bfa5e88906185644aa53cf0131f22b479f20de6d6305bdca1c4033967e6`; UEFI, `57517ef892830da3121fdad17a05c8eb5e94a7a0f009d532af5b9a613dd774a0`. El `/bin/sh` compilado conserva `e09fda492083fc9650f0f2c9f1fb6cf8c53d93a8d95fb9fd59a3882572b927a5`, 88.160 bytes y modo 0755.
- Suite integral sobre esa BIOS: **TOTAL 3851 | PASSED 3851 | FAILED 0**, código 0. Las cinco condiciones T-022 volvieron a pasar dentro de la suite. Los **1940 pendientes** quedaron fuera del cómputo: 1349 `PENDIENTE`, 184 `RESUMEN-DE-EPOCA` y 407 `SIN-SUSTRATO`. El smoke UEFI/OVMF de la misma build pasó **4/4**.

## T-023: trazas serie apagadas y controlables (cerrado)

- Un `AtomicBool` apagado por defecto gobierna todos los emisores `[SYS]`, `[RAMFS]` y `SCHED:` sin cambiar las operaciones medidas. Es independiente del trazador TSC de `/proc/syscalls`.
- `/proc/sys/portix/traza` devuelve `0`/`1` y acepta `on`/`off`/`0`/`1`. La suite activa las trazas sólo alrededor de T1b, T1c y el tramo de JVM que alimenta T-014b; seis aserciones permanentes cubren el interruptor. El anillo serie comprueba el cupo antes de extraer de la UART y la entrada interactiva larga se pauta a 5 ms/byte, sin cambiar los 1000/4100 bytes, CRC ni rechazo exigidos por T-022.
- Control `before` sobre `d0e684a40685623abaebb4e378aea24968af2271d6b66b10c39d718ca11c5552`: código 2 esperado; 162 líneas en arranque + `ls`, una `[RAMFS]` y una `SCHED:` iniciales, nodo ausente y desactivación sin efecto. El umbral <200 ya se cumplía en este arranque; el defecto funcional es la imposibilidad de apagarlas.
- Imagen corregida `c82f3a45c68b9cde6124a74b255982159f74447273c6015cc660741cedbda603`: **8/8, código 0**. 160 líneas, cero trazas iniciales; con `1`, 10 `[SYS]`, una `[RAMFS]` y una `SCHED:`; con `0`, todas vuelven a cero. `ls` siguió operativo.
- Build A/B limpia **146,3 s, código 0**; BIOS/dual `c82f3a45c68b9cde6124a74b255982159f74447273c6015cc660741cedbda603`, UEFI `097e8bb4b93f1be804b005d35557add2d2bec5163fc15bd35f04853e8b0a5415`, kernel `4167d5b4b9a2edc5f86a6d90329aa8d4110d10698819a17891222ae95d2cdd5d`. Host de aquella pasada **283 OK/4 skips** y smoke UEFI **4/4**.
- Build final limpia **149 s, código 0**: BIOS/dual `8d1d4932ccf6b783077e449c881e36b4923c327adc2be167d7d903204c9deb3c`, UEFI `7fe52b20c5fcd6d4b86a731ecf9a7805f7b3a4970ac7f72930aa976cbe9c9376`, kernel `e6ed0eda6ad8b8aba4ec14c909806d6976a55e8e3ffd4ae645a7200c6cdca3a1`. La sonda final sobre esa BIOS pasó **8/8, código 0**, con 160 líneas y activación/desactivación efectiva. Host **286 OK/4 skips** y smoke UEFI **4/4**.
- Suite BIOS integral: **TOTAL 3857 | PASSED 3857 | FAILED 0**, código 0. Incluye T-022 **5/5**, T-023 **6/6** y T-014b con `perezoso max=34389, ansioso max=8`. SHA-256 del log: `1c981f934d98ff899c69bbd5797382e3ab7ed8df3db2af5fac916c11b07b2e19`. Los **1940 pendientes** quedan fuera del cómputo: 1349 `PENDIENTE`, 184 `RESUMEN-DE-EPOCA` y 407 `SIN-SUSTRATO`.

## Límites de este resultado

- No se ejecutó GitHub Actions; el workflow añadido debe validarse también en el servicio remoto.
- No se probó hardware físico, ni todas las aplicaciones o distribuciones Linux, ni reproducibilidad bit a bit.
- Los marcadores históricos de comandos como `cosmos`, `chronos` y partes de la recertificación no son prueba de soporte “oficial”, “completo” o “certificado”.
- Una pasada integral verde no demuestra estabilidad repetida ni elimina la variabilidad de latencia de T-026. Los 1940 pendientes siguen sin verificarse.
- La suite histórica 3844/3844 es anterior a T-021/T-022; el resultado que cubre ambos cambios es la pasada posterior **3851/3851**.
- El smoke UEFI 4/4 comprueba arranque y SMP bajo OVMF, no una suite integral UEFI ni hardware físico.

Los resultados anteriores se midieron con registros temporales de build, serie y sondas. Por la política vigente de conservar únicamente código en el Workspace, esos artefactos no se mantienen aquí; las ejecuciones nuevas usan almacenamiento fuera del repositorio. Las evidencias históricas versionadas bajo `docs/evidencias/` conservan su alcance original y no se presentan como registros de T-021.
