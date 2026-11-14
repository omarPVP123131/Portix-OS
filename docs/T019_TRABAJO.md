# T-019 — Trabajo persistente

**Iniciado:** 2026-11-03  
**Estado:** CERRADO (2026-11-03); A/B reproducido, fixture 7/7, aceptación literal, T-015 20/20 y suite completa 3857/3857 sobre la imagen limpia v4.

## Objetivo y criterios

Los topes de seguridad de 10 s en `read`/`write` de tuberías y `fifo_open` no deben convertir un bloqueo real en EOF o cuenta corta. Sustituirlos por espera despertada por evento (datos/espacio, cierre o señal), sin plazo que cambie la semántica.

Criterios del ticket:

1. `sleep 15 | cat` debe terminar por cierre real a los ~15 s, no a los 10 s.
2. `cat fifo` sin escritor debe seguir bloqueado después de 20 s y poder interrumpirse por SIGINT.
3. Las tuberías con datos, cierre de extremos y señales existentes no deben retroceder.
4. A/B sobre imágenes identificadas; no declarar una corrección sólo por inspección estática.

## Restricciones de trabajo

- Guardar diagnóstico, hashes y resultados en este documento y `evidencias/t019/` después de cada hito.
- No compilar ni lanzar otra VM en paralelo en el anfitrión de ~2 GiB.
- No relajar las pruebas para ocultar esperas; medir con reloj monotónico del anfitrión y marcas del invitado.
- Conservar T-024 como pendiente no reproducido; su instrumental no se modifica para este frente.

## Estado actual

- T-024 sigue PENDIENTE y sin reproducción: 42/42 intercambios aislados y 4/4 con runner completo; no se presenta como corregido.
- La imagen “antes” de T-019 reprodujo 5/7 y los retornos de `open` a 10 s; sus artefactos y hashes están preservados aunque el árbol temporal se liberó por espacio.
- La v2 incremental pasó 7/7, pero no es la certificación final. La v3 compiló limpia, no se probó: la revisión de cierre la sustituyó por v4 antes de certificar.
- La v4 usa generaciones acotadas a cada intento y un orden único `FIFOS → PIPE_TABLE` para que último cierre y nueva apertura no se crucen. La sonda literal está compilada sintácticamente, todavía no ejecutada en QEMU.

## Localización y fixture A/B

- La lectura `PipeRead` ya no tiene tope desde T-005b/defecto 29. La escritura de tubería usa `TOPE_BLOQUEO_TICKS=60_000` (10 min como red, no 10 s). El tope de 10 s claramente vigente está en `process::fifo_open` (`1000` ticks).
- `fifo_open` también devuelve el fd al vencer o con cualquier señal pendiente; el arreglo deberá devolver `EINTR` y equilibrar referencias, no sólo borrar la constante.
- Nuevo fixture `scripts/sondas/t019_esperas.c`: pipe con escritor a 15 s, `open` FIFO con SIGALRM a 22 s, apertura pareada a 15 s y `O_NONBLOCK`/ENXIO/datos. Siete condiciones con tiempos de `open`/`read`.
- Compilación estática con `-Wall -Wextra -Werror` correcta. Fixture SHA-256 `5b5e6e8157d1e15fa7c1cdfcffe4d25ed426738f81a34924cb99368787983225`.
- Control Linux: **7/7, RC 0, 52 s**. Pipe 15 000 ms; FIFO+SIGALRM `open=-1/EINTR/22 001 ms`; pareja `open` 15 000 ms; nonblock correcto. Log `evidencias/t019/linux-control.log`.
- Nueva `scripts/sonda_t019_esperas.py`: RC 0 PASS, RC 2 condiciones fallidas, RC 1 arnés; guarda serie y JSON. Compilación de script correcta.
- Otro reinicio borró `/var/tmp` y el toolchain antes de copiar la sonda a la build externa. La imagen anterior ya no está disponible; no se afirma que lo siga estando.

**Próximo paso:** restaurar toolchain, build limpia con `--no-run`, y ejecutar el fixture sobre la imagen anterior al cambio. Se espera medir el retorno prematuro de FIFO a unos 10 s.

## Antes reproducido en QEMU

- Build limpia `--no-run --no-vm --no-iso`: **137 s, RC 0**. BIOS/dual `1ca801522fc5a326f0c010e88edad25e96205b24f748bb8be020144deeefd850`; UEFI `a23e7ab9fc4a91da046dad65036787ad3b41962b6386750cac6056591f1ae6ee`; kernel `e6ed0eda6ad8b8aba4ec14c909806d6976a55e8e3ffd4ae645a7200c6cdca3a1`.
- Mismo fixture que en Linux: **5/7, RC 2 esperado**, 40,1 s. `PipeRead` pasó con 15 010 ms y un byte; `fifo_open` con SIGALRM devolvió fd=3 a **10 000 ms**, no `-EINTR` a 22 s; la apertura pareada también volvió a **10 000 ms**, aunque el dato llegó a los 15 s.
- Los cuatro controles `O_NONBLOCK` pasaron y deberán permanecer verdes. Evidencia `before.log`, `before-result.json` y `before-serial.log` (21 475 B, SHA-256 `2ac372878e7a7225553abc406d032635b8e3fbc6cfbe7e5819cfe4246f418bdc`).

## Cambio aplicado después del control

- `pipe_alloc_fifo()` crea la tubería retenida por FIFOS con `readers=writers=0`: ya no hay extremos base ficticios.
- Cada intento real de apertura incrementa su lado, incluso mientras espera; así dos `open` bloqueados pueden encontrarse. La espera comprueba el contador real del extremo contrario, sin plazo.
- Una señal que de verdad interrumpe (`senal_interrumpe`, no SIGCHLD ignorado) cierra la referencia del intento y devuelve `-EINTR`. La apertura ya no puede terminar en éxito por vencer 1000 ticks.
- `O_NONBLOCK` mantiene ENXIO sin lector y libera una entrada vacía recién creada. No se modificaron `PipeRead`, escritura de pipes, plazos de sockets ni el fixture entre antes y después.
- `git diff --check` correcto. Un `cargo fmt --check` global mostró diferencias preexistentes en otros archivos y no se usa como validación de este cambio.

**Próximo paso:** build limpia “después” y repetición del mismo fixture/binario de sonda. Debe dar 7/7: FIFO SIGALRM `EINTR` a ~22 s y pareja `open` a ~15 s.

## Después v1: dos correcciones verdes y una carrera nueva

- Build limpia **140 s, RC 0**; imagen `cab941ae1ab16264dae22f2795fc181b59b8be04b50aa877c102294b916b8b72`, kernel `e0369ed54735b92b9a6bff5d8101759cfa9f7c605147538a3e30816cc298314f`.
- El primer intento de sonda no arrancó por ENOSPC al crear la copia de imagen; quedó como fallo de arnés. Se liberó únicamente el árbol temporal “antes”, se verificó de nuevo el hash y se repitió.
- Mismo fixture (`5b5e6e81…`): pipe **15 010 ms**, FIFO+SIGALRM **22 000 ms, errno 4**. Después el escritor de la prueba pareada abrió/escribió/cerró antes del siguiente turno del lector; éste quedó esperando y la sonda terminó por plazo, **RC 2**, sin resultado global.
- Causa acotada: mirar sólo `writers > 0` pierde un extremo que ya completó `open` y `close`. La v2 añade testigos `lector_abierto`/`escritor_abierto` por instancia. Un intento interrumpido no los marca; se borran junto con FIFOS cuando el último extremo real cierra. Los contadores presentes siguen permitiendo que dos aperturas bloqueadas se encuentren.
- Artefactos de esta iteración: `build-after-v1.log`, `after-v1.log`, `after-v1-result.json`, `after-v1-serial.log` y sus hashes.

**Próximo paso:** compilación incremental v2 sólo para iterar la carrera medida y ejecutar el fixture; un pase todavía necesitará build limpia final.

## Después v2 incremental y ajuste v3

- Build incremental v2: **45 s, RC 0**, imagen `e5d502596e4349976d0b9cf371aeb8c60eff65a0588e5390c6b82cd4b0e67e12`, kernel `3d53755fd22dd1b0d0a711fad33678302e5c7751c7256533269f9178452ff112`.
- Fixture idéntico: **7/7, RC 0, 52,1 s**. Pipe 15 010 ms; FIFO SIGALRM/EINTR 22 000 ms; pareja FIFO `open` 15 010 ms y dato correcto; ENXIO, aperturas no bloqueantes y dato no bloqueante correctos. Artefactos `after-v2-inc*` y hashes.
- Revisión de ciclo de vida antes de certificar: los booleanos de v2 habrían dejado una apertura antigua desbloquear otro intento posterior mientras la instancia siguiera viva. La v3 guarda `u64` de generaciones completadas y la base de cada intento; sirve el extremo actual o una generación distinta posterior, no una completada antes de esa espera. La interrupción no incrementa la generación y el último cierre elimina toda la instancia.
- Nueva aceptación literal `sonda_t019_shell.py`: pipeline de 15 s, FIFO en primer plano 22 s, Ctrl-C y recuperación del shell. No sustituye al fixture nativo, que es quien distingue `open` prematuro de un `read` todavía bloqueado.

**Próximo paso:** build limpia v3/final, mismo fixture A/B, sonda literal, T-015 y suite/regresiones. No cerrar con la v2 incremental.

## v3 compilada, v4 antes de las pruebas

- La build limpia v3 terminó en **133 s, RC 0**; imagen `6e5e39e0d7d9d641e57d9019b2e6f07f38a685e8175226c360921340a143f241`, kernel `eaf52babcba366284607af2c92897ec3535d3d15611a8b3eed68beac3b72d81c`. No se ejecutó la sonda sobre ella.
- Antes de usarla se revisó la ventana entre `in_use=false` y `fifo_forget`: una apertura podía cruzarse con el último cierre. La v4 elimina `fifo_forget` y hace el último cierre con `FIFOS → PIPE_TABLE`, el mismo orden que `fifo_open`; entrada y contadores cambian atómicamente frente a otra apertura. Los caminos que sólo consultan no mantienen ambos cerrojos a la vez.
- `git diff --check` y compilación sintáctica de las dos sondas correctos. Esto no es una prueba QEMU.

**Próximo paso:** build limpia v4; si compila, repetir fixture, sonda literal y regresiones. La build v3 queda como artefacto de compilación no certificable.

## Resultados de la imagen limpia v4

- Build limpia **141 s, RC 0**. BIOS/dual `5f9ae24b09f577e3cc87a7694b979c0fae91b9c791bd02f410193174a2ba387e`; UEFI `40faf31fafcd1726ca48c07c46e1998668cb5736954d56397b3755b53aa0ec6c`; kernel `65685aab8751be4cb4fb31b6f2e2c1e79a1ba41807ba9b424ab654eb3c1bc575`.
- Fixture nativo idéntico al A/B: **7/7, RC 0, 52,1 s**. Pipe 15 020 ms; FIFO+SIGALRM `open=-1/EINTR` a 22 000 ms; pareja `open` 15 010 ms y dato correcto; ENXIO y nonblock/datos verdes. `final-native*` y hashes.
- Una ejecución de shell quedó inconclusa al desaparecer el proceso del anfitrión antes de JSON/serie; no se cuenta. La siguiente llegó a medir el comportamiento correcto, pero RC 2 por exigir erróneamente `PROC: create` en un fork/exec. Se preservó como fallo de arnés y se corrigió la sonda para seguir el PID hijo; no hubo cambio de kernel.
- Repetición literal con arnés corregido: **RC 0**. `sleep 15 | cat` terminó en **15,160 s**; `cat /tmp/t019-shell-fifo` no salió durante **22,000 s**; Ctrl-C terminó ese PID como `/bin/cat` y el shell respondió después. `final-shell*` y hashes.
- T-015: **20/20 vueltas, 4,1 s**, cero datos distintos y ningún cuelgue. `final-t015.log`.
- Suite completa lanzada sobre la misma BIOS `5f9ae24b…`; resultado total todavía desconocido. No se actualiza T-019 a cerrado con resultados parciales.

**Próximo paso:** esperar el `TOTAL` de la suite y ejecutar controles de anfitrión sin VM activa. T-024 continúa pendiente y no reproducido.

## Primera suite: parcial y entorno restaurado

- La primera pasada llegó a **743 PASS / 7 FAIL**, sin `TOTAL`, y se detuvo deliberadamente. Un fallo fue T-025 con aceleración 1,09; los otros seis fueron la compilación/descarga/ejecución en cascada de fixtures Rust porque tras el reinicio sólo quedaba `rustup`, sin `cargo` ni `rustc`. No se presenta como suite completa ni como fallo FIFO.
- Log `suite-1-environment-stopped.log`, SHA-256 `e42b3d23e7bd1611babd4a82f16bd5a38b5eb3a1ea69aded89decdec40516405`.
- `scripts/entorno.sh` restauró nightly 1.101.0, NASM y QEMU. Las compilaciones exactas de `t015_sueno.rs` y `t028_reloj.rs` terminaron RC 0 y produjeron ELF estáticos; hashes en `fixtures-rust-retry-hashes.txt`.
- Dos primeras dirigidas no midieron el benchmark por elegir títulos que no contienen esa aserción; no cuentan como repeticiones de T-025. La sección correcta, `T1 y T-001`, midió **aceleración 1,76, PASS**, con CPUs 0 y 1. Sus fallos por BusyBox de secciones omitidas y su RC parcial no certifican la suite.
- Se lanzó una segunda suite completa con toolchain comprobado y la misma BIOS `5f9ae24b…`; el resultado sigue pendiente.

**Próximo paso:** conservar el `TOTAL` de esta segunda pasada. Si vuelve a fallar, no cerrar T-019 ni sustituir el total por las dirigidas.

## Cierre certificado

- Segunda suite completa sobre BIOS `5f9ae24b…`: **RC 0, 2530 s, TOTAL 3857 | PASSED 3857 | FAILED 0**. Los **1940 pendientes** permanecen fuera del cómputo (1349 `PENDIENTE`, 184 `RESUMEN-DE-EPOCA`, 407 `SIN-SUSTRATO`). T-025 midió aceleración 1,83 y toda T-015/T-028 pasó, incluidos los fixtures Rust y el FIFO 10 veces. Log `suite-final.log`, SHA-256 `c76701e09bb96e284f60577872e9bc6d0a6cdbe83bec95f7c4e9771e8273d39b`.
- El total ejecutable es 3857; los números crecientes `TEST n` no son el total del resumen. No se contabilizó la primera pasada detenida ni ninguna dirigida como certificación.
- Imagen original verificada intacta después de la suite: BIOS/dual `5f9ae24b09f577e3cc87a7694b979c0fae91b9c791bd02f410193174a2ba387e`, kernel `65685aab8751be4cb4fb31b6f2e2c1e79a1ba41807ba9b424ab654eb3c1bc575`.
- Host sin VM activa: **292 pruebas OK, 4 skips**; auditoría estricta de 4913 bloques sin hallazgos; changelog y enlaces correctos antes y después de documentar el cierre. `host-final-prechangelog.log` y `host-final.log`.
- Después de las pruebas se corrigieron únicamente dos comentarios obsoletos en `syscall/mod.rs` (“10 s” → red de 10 min en escritura y espera sin tope en lectura). No hubo cambios ejecutables ni de constantes tras la imagen certificada.
- T-024 sigue **PENDIENTE**, sin corrección ni causalidad demostrada. Este cierre no lo modifica.
