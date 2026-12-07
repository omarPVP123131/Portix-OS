# Certificación local — 2026-11-12

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Nota (2.1.0, 2026-11-28).** Registro fechado: se conserva tal cual. Las imágenes `portix-uefi.{img,iso,vdi,vmdk}`, `portix-dual.img` y `portix-ventoy-sim.img` que cita se eliminaron en 2.1.0; hoy `portix.img` arranca en BIOS y en UEFI y `portix.iso` es híbrida (ver [`docs/BOOT.md`](../BOOT.md)).

Este informe registra **únicamente resultados observados en este Workspace**. Los archivos de
`build/` son artefactos locales; su presencia aquí no equivale a publicar evidencia en el
repositorio ni a ejecutar el workflow remoto de GitHub Actions.

## Identidad y entorno

- Base: commit `90bd225` (único commit del historial disponible en este dump).
- Rust/Cargo: `1.102.0-nightly (3ef0c22cd 2026-11-11)`.
- QEMU 10.0.13, NASM 2.16.03, Python 3.13.16, OpenSSL 3.5.x, `mke2fs`/`e2fsck` de e2fsprogs.
- **El toolchain no vive en el workspace.** `/home/user` tiene un techo de ~120 MB y `.rustup`
  pesa 664 MB; tenerlo dentro truncaba la instantánea y se perdían `.git/`, `build/` y el propio
  toolchain entre sesiones. Se reinstala con `./bootstrap.sh` en ~47 s y se coloca en
  `/opt/devtools`. El workspace quedó en **82 MB persistentes**.

## Artefactos certificados (SHA-256)

| Artefacto | Tamaño | SHA-256 |
|---|---:|---|
| `portix.img` (BIOS, dd/USB) | 2085.0 MB | `0f0aeaeb3d318f146c455292a480249e083383c05d29365c62468a32b5dfcad8` |
| `portix-dual.img` (BIOS legacy) | 2085.0 MB | `0f0aeaeb…` (idéntico a `portix.img`) |
| `portix-uefi.img` (GPT+ESP) | 2113.0 MB | `82563e33a4ae6ae0760fb0ff28dfc23a87922d17877049a0c5554c1b203db622` |
| `portix-uefi.iso` (EFI-only) | 64.4 MB | `9f3640794607a61d42360d5408a46cac09ae0a40ff620e0f5a4135f81f5f67d4` |
| `portix.iso` (dual BIOS+UEFI) | 67.7 MB | `8ebc58fcb7838d895daf98d55a0798df7c01504c3ce4b456aee88714a5b29b7e` |
| `portix-ventoy-sim.img` | 64.0 MB | `13e193b2ae3bc22180c47227446b6bbc31bfc04423698ef845f3039150762a37` |

`kernel.bin`: 3 422 248 B. Build (`build.py --no-run --no-vm`): **rc 0**.

## Resultados de re-consagración (`recertify.py`)

Dos pasadas consecutivas con veredicto **`[PORTIX-CHRONOS-MASTER-PASS]`**
(`recert5.log` y `recert6.log`):

| Fase | Resultado en ambas pasadas |
|---|---|
| Auditoría estricta de pruebas | **0 hallazgos** (4913 analizadas: 0 tautologías, 0 errno genérico, 0 sin rama de fallo) |
| Suite interactiva de uso real (QEMU) | **128/128 PASS, 0 FAIL** |
| Épica 58 — Señales POSIX (suite completa) | **completada**, 8 pruebas 4896-4903 capturadas |
| Épica 59 — Trazador TSC y silicio | **31/31 PASS** |
| Cadena de depuración Ring 3 (`/bin/dbg`) | **64/64 PASS** |
| Épica 60 — ABI congelada / bare-metal | **10/10 PASS** |
| Ciclo 49 — arranque UEFI real (OVMF) | **4/4 PASS** |

Suite headless completa: ver `suite_cert.log`.

## Correcciones aplicadas en este lote

Cuatro defectos **del arnés de pruebas**, no del sistema. Ninguno relaja una aserción.

1. **TEST 2601 colgaba la suite POSIX entera** (T-047b). `sys_select(0,0,0,0,0)` — `nfds=0` con
   `timeout` NULL — es espera infinita por contrato (verificado contra Linux real: `timeout 3`
   no retorna). El invitado se bloqueaba y los 2308 tests siguientes se evaluaban sobre un log
   truncado, produciendo el histórico `FAILED: 2321`. Ahora el test verifica el bloqueo con un
   hijo y lo desbloquea con `SIGTERM`, esperando `EINTR`. Guardián ampliado en
   `test_select_zero_timeout.py`.
2. **`monitor_cmd` abortaba la suite interactiva** al conectar al socket HMP sin reintentos.
   Un `FileNotFoundError` en el paso [7] subía hasta `main()` y mataba la suite
   (`sin patrón de resultado`). Nuevo `_conectar_monitor()` con reintentos y plazo.
3. **Épica 58 con plazo fijo de 420 s** alcanzaba el ~0,85 % de la suite (39 KB de 4,5 MB) y
   declaraba `suite completada=False` sin fallo real. Plazo configurable por
   `PORTIX_POSIX_TIMEOUT` (1800 s por defecto).
4. **T-045 — la consola transportaba bytes binarios.** Medido sobre la serie íntegra: 40 NUL y 2
   volcados `[SERIE-BULTO]`. Tres causas: `Terminal::write_bytes` mandaba la cadena cruda al
   UART; `portix-fuzz` escribía un `[0u8; 32]` a un fd pseudoaleatorio (a veces stdout); y dos
   mensajes de `test_posix` usaban escape doble y emitían un NUL real. Resultado tras el arreglo:
   **0 NUL, 0 ruido, 0 volcados** (`4.54 MB, ruido real 0 (0.0000 %)`). Guardián permanente en
   `test_serie_sin_binarios.py`, comprobado contra la captura anterior.

Además: `recertify.run()` anteponía al `PATH` la ruta fija `~/.cargo/bin`, inexistente cuando el
toolchain vive en `CARGO_HOME`; ahora usa `CARGO_HOME`.

## T-033 cerrado con la pasada certificada (12-11-2026)

La prueba que define el ticket **ya se ejecutaba dentro de la suite global** (`headless_runner.py`): tras
`run pkg deb-add openjdk-21-jre-headless` (41 .deb, 42 MB, SHA-256 verificado por `pkg`), ejecuta
`run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -version` con **`timeout=120.0`**, el mismo plazo del
ticket. En la pasada certificada (`suite_cert.log.gz`, 3857/3857) el resultado fue:

| Medición | Valor | Límite | Resultado |
|---|---|---|---|
| `java -version` | **10,1 s** | 120 s | PASS (11,9× de margen) |
| `T010Java` completo | 23,9 s | — | PASS |
| `pkg deb-add openjdk` | 318 s | — | PASS |
| Sección Java (17 comprobaciones) | **17 PASS / 0 FAIL** | — | PASS |

Las 17 comprobaciones cubren JVM HotSpot real (libjvm.so de 22 MB, 11 hilos), `os.name=Portix`,
4×20 000 `synchronized`, ExecutorService con futures, ArrayBlockingQueue de 300, E/S de 2 000 líneas en
ext2, `Thread.sleep` medido con `nanoTime`, **100 000 NPE implícitas resueltas por el JIT con
SIGSEGV/`ucontext`**, ordenación de 100 000 enteros con GC de 128 MB y `ClassCastException` con traza.
Predicados de la misma pasada: delta de páginas desde fichero dentro de 1000–34389, mapeo perezoso ≤ 34389,
ansioso ≤ 8, hueco < 300 000 µs e IRQ perdidas < 600.

**Qué cambió respecto de la ronda anterior:** la nota histórica decía «no hay Java en la suite global»;
esa premisa era **falsa** y por eso el cierre quedó pendiente sin necesidad. La serie 114 (>120 s), 116
(46,4 s) y 118 (>120 s) se explica como regresión de rendimiento por el shootdown TLB por página
(1 687 740 durante `java -version`) y los defectos de orden de liberación, ya corregidos con lotes y
fail-closed.

**No se reclama:** reproducción del timeout en un kernel vulnerable conservado (114/118 ya no existen),
prueba en hardware físico, ni ausencia de carreras residuales en silicio real. Evidencia recortada en
`docs/evidencias/t033-cierre/t033-java-verde-certificado.txt.gz`.

## Comportamiento observado que NO se certifica como corregido

- **Intermitencia de `/bin/dbg` bajo carga.** En dos de siete ejecuciones de `recertify`, la
  sonda `dbg_probe` falló los 6 casos de breakpoints condicionales con `(salida): ''` —el
  invitado no devolvió nada en 60 s— y en cascada los de watchpoints. **Cuatro ejecuciones
  aisladas** (incluida la secuencia interactiva → `dbg_probe`) dieron 64/64, y las dos pasadas
  certificadas también. El patrón (varios comandos seguidos sin salida, tras `run yes` y
  `wp-demo`) apunta a la consola o al planificador bajo carga, no al código de depuración. **No
  se determinó la causa raíz**; queda como pendiente. Los plazos por comando de `dbg_probe` no
  se ampliaron para no enmascararlo.
- **T-045, pérdida de bytes bajo carga** (0,9 % de `À`): no se reprodujo en cinco capturas, pero
  no hay medida dirigida que la descarte.
- **T-024** (pausa de ~60 s): no se reprodujo; sigue abierto.

## Límites de esta certificación

- **No se probó hardware físico.** Todo es QEMU (BIOS y UEFI/OVMF).
- **No se ejecutó GitHub Actions** ni ningún workflow remoto.
- El runner headless y `recertify` corren en el mismo Linux anfitrión del sandbox; no hay
  verificación externa independiente de las imágenes más allá de `e2fsck`/`debugfs` del host.
- La reproducibilidad **byte a byte** de la build no se afirma (T-010 sigue abierto).
- Los pendientes explícitos de la suite POSIX (1941 marcados `PENDIENTE`/`SIN-SUSTRATO`/
  `RESUMEN-DE-EPOCA`) quedan **fuera del cómputo** por diseño y no se cuentan como aprobados.
