# T-024 — Diagnóstico persistente

**Actualizado:** 2026-11-03 (control SIGSTOP/SIGCONT)  
**Estado:** PENDIENTE; 42/42 intercambios aislados y 9/9 observaciones con runner completo (tres bajo carga CPU), sin reproducción natural. El retardo inducido valida el detector, no una corrección ni la causa histórica.

## Objetivo

Explicar la pausa histórica de unos 60 s alrededor de `[HTTPD-TLS] conexion TCP aceptada de [::1]:` sin ampliar plazos ni relajar la aserción. Hay que distinguir entre:

1. ausencia de actividad del invitado o pausa de QEMU/el anfitrión;
2. bloqueo del hilo lector del runner;
3. espera real dentro de `accept4`/TLS en Portix.

## Reglas de trabajo

- Usar `time.monotonic()` para los plazos.
- Conservar en este documento hashes de imagen, comandos, resultados y próximos pasos después de cada hito.
- Guardar fuera del Workspace las imágenes y los logs voluminosos; resumir aquí las evidencias para sobrevivir a los reinicios del entorno.
- No declarar corregida una intermitencia por una sola pasada verde.
- No ejecutar GitHub Actions ni afirmar validación en hardware físico.

## Estado actual

- T-023 permanece cerrado: suite BIOS 3857/3857, sonda 8/8 y UEFI 4/4 ya documentados.
- T-024 estaba pendiente desde la suite histórica 73a. La salida llegó después del plazo y las comprobaciones posteriores sobre esa misma salida pasaron; no se demostró causa.
- Ya hay sonda permanente, diagnóstico del lector y mediciones QEMU. La pausa no se reprodujo; la próxima recurrencia debe conservar pila/pipe/QMP y epoch/volcado para decidir la causa.

## Preparación guardada antes de QEMU

- La aserción actual está en `headless_runner.py`: exige `[HTTPD-TLS] conexion TCP aceptada de [::1]:` en 60 s y después comprueba HTTP 175 B y el resumen del servidor.
- El runner ya tenía reloj monotónico, copia privada sincronizada y volcado al fallar. Se añadió sólo diagnóstico: lecturas/bytes del hilo lector, última actividad y `select()` no destructivo del pipe antes de enviar `^]` o consultar QMP.
- Nueva `scripts/sonda_t024_accept4.py`: repite el camino completo curl + httpd + TLS por `::1`, con puerto distinto por iteración. Si `accept4` llega tarde, conserva la medida y la iteración sigue siendo FAIL.
- Nuevas `scripts/test_sonda_t024.py`: **2/2 OK**; una llegada dentro del plazo puede pasar y una llegada a 62 s queda medida pero no puede pasar. También pasó `py_compile` y `git diff --check`.
- Se corrigió antes de QEMU un error de importación del nuevo script al cargarlo como paquete; no fue un fallo del invitado.

**Próximo paso:** build limpia identificable y tanda inicial dirigida. Si no se reproduce, aumentar repeticiones sin declarar causalidad ni corrección.

## Build base y comprobaciones de anfitrión

- `check_repo.py`: **288 pruebas OK, 4 skips**, 0 hallazgos de auditoría y enlaces correctos. Log persistente: `evidencias/t024/host-pre.log`.
- Build desde copia nueva sin `build/` ni `target/`: **132 s, código 0**. Log y huellas en `evidencias/t024/build-base.*`.
- BIOS/dual: `b11c4845380bb88c82abdcfb054ed63dbf02a0b7947eed9d4404d1c20029a14d`.
- UEFI: `d0d6eede718964a706993e0f35c3ea62003011dbfded75f294a60d7c98ed4f0e`.
- Kernel: `e6ed0eda6ad8b8aba4ec14c909806d6976a55e8e3ffd4ae645a7200c6cdca3a1`, idéntico al de la validación final T-023; los cambios posteriores son de runner/sondas/documentación.

**Próximo paso:** cinco iteraciones de la sonda T-024 sobre la BIOS `b11c4845…`; el resultado aún no existe.

## Intento 1: arranque degradado, no medición de accept4

- La primera ejecución terminó antes de cualquier iteración: la BIOS `b11c4845…` informó sólo `ATA [sec/master] ATAPI ... QEMU DVD-ROM`, `Boot desde CD-ROM detectado`, `mount_ok=0` y `[MODO DEGRADADO]` sin PID 1.
- Es una reproducción del síntoma T-032, no evidencia de una pausa `accept4`. No se cambió la imagen ni se relajó el arranque exigido.
- Evidencia persistente: `evidencias/t024/sonda-5-serial-degradado.log` (7 145 B, SHA-256 `5b34617232b72574f972cb59993a92b32723bee19916a1b8df5d15d523cffb49`), salida y JSON inicial en el mismo directorio.
- El script la clasificó inicialmente como `harness_error`/RC 1 porque esperaba PID 1. Se corregirá para que un modo degradado del invitado quede como fallo funcional de arranque/RC 2, no como defecto del arnés.

**Próximo paso:** guardar la clasificación corregida y repetir el arranque sobre la misma imagen. T-024 sigue sin mediciones.

## Intento 2: dos pasadas y falso negativo de orden en la sonda

- La clasificación de arranque quedó corregida y cubierta por controles; la segunda ejecución arrancó con raíz y PID 1 sobre la misma BIOS.
- Iteraciones 0 y 1: PASS completas; `accept4` en **1,572 s** y **1,571 s**. Iteración 2: `accept4` en **1,547 s**, HTTP 200, resumen y prompt llegaron todos, pero el servidor imprimió `[HTTPD-TLS-RESUMEN]` antes del HTTP 200 del cliente.
- La primera versión de la sonda buscaba el resumen sólo después del HTTP y marcó un falso fallo a los 60 s. No es una regresión de Portix ni una reproducción de T-024.
- Evidencia preservada en `evidencias/t024/sonda-5-retry-*`; la serie de 22 122 B tiene SHA-256 `89f1a4b7d9af794adb95f3401192d99ade1123799de3a5a9badff0e28e3fd627`.
- La sonda ya busca accept, HTTP y resumen independientemente dentro de la misma orden y espera el prompt después del último patrón. **4/4 controles de arnés OK**, incluido el orden concurrente.

**Próximo paso:** repetir la tanda de cinco con el arnés corregido. Hasta ahora hay dos intercambios válidos y ningún `accept4` tardío.

## Intento 3 interrumpido por reinicio del entorno

- Al continuar, el proceso ya no existía y `/var/tmp` había perdido la build, la imagen y la serie. El log persistente `sonda-5-fixed.log` quedó en **0 bytes**: no hay ninguna iteración ni resultado que interpretar.
- No se cuenta como pasada ni como fallo del invitado. Las evidencias de los intentos 1 y 2 y todos los cambios de scripts sí permanecen en el Workspace.
- Próximo paso: restaurar toolchain, repetir build limpia y relanzar la sonda; identificar la nueva imagen por su propio hash, sin reutilizarlo como si la imagen antigua siguiera presente.

## Rebuild tras el reinicio

- Toolchain restaurado: Rust nightly 1.101.0, NASM 2.16.03 y QEMU 10.0.13.
- Nueva copia externa sin `build/`, `target/` ni `.git/`. La generación llegó al resumen completo de artefactos en **151,6 s**.
- Error de operación corregido para futuras ejecuciones: se invocó `build.py` sin `--no-run`, por lo que después de generar intentó abrir QEMU/SDL. Ese lanzamiento accesorio se detuvo antes de la sonda; no se contará como RC 0 de una build limpia ni como prueba QEMU.
- BIOS/dual nueva: `108408fabe1ed871f9d98e495c0d8da50fccf21c22e549eefad56fa89b17aa20`; UEFI `178093c028b340674cf35df987bb4e513dfbc4c4d91b294575fce085f401336b`.
- Kernel: `e6ed0eda6ad8b8aba4ec14c909806d6976a55e8e3ffd4ae645a7200c6cdca3a1`, otra vez idéntico. Hashes y log persistentes en `evidencias/t024/build-retry*`.

**Próximo paso:** tanda de cinco sobre la BIOS `108408fa…`, sin otra instancia QEMU activa.

## Intento 4: tanda corregida 5/5

- BIOS `108408fabe1ed871f9d98e495c0d8da50fccf21c22e549eefad56fa89b17aa20`; sonda RC 0, **5/5 PASS**.
- `accept4`: 1,597; 1,570; 1,619; 1,556; 1,576 s. Máximo **1,619 s**. HTTP 175 B, resumen y prompt correctos en las cinco; sin llegadas tardías.
- Total acumulado hasta aquí: **7 intercambios válidos** en dos BIOS con el mismo kernel `e6ed0eda…`, sin reproducción de la pausa histórica.
- Evidencia persistente: `sonda-5-rebuilt.log`, `sonda-5-rebuilt-result.json` y serie de 31 399 B con SHA-256 `5f17b4ba56c60db1f81ae2dca07fb45a27376883fda711e11bb67306391bfcba`.

**Próximo paso:** ampliar repeticiones y revisar la traza histórica. Estas pasadas no demuestran reparación ni causalidad.

## Tanda ampliada 30/30 y lectura histórica

- Sobre BIOS `108408fa…`: **30/30 PASS**, RC 0; HTTP/resumen/prompt 30/30, cero llegadas tardías. `accept4` mínimo 1,541 s, mediana 1,564 s, máximo **1,611 s**.
- Total acumulado: **37 intercambios válidos**; no se reproduce la pausa. Serie `sonda-30-serial.log` (150 601 B), SHA-256 `d44f4b2913a7dfa75e1446342cfe4bdb887674a396dcbb91df8a328ffba7af04`; JSON y hashes en el mismo directorio.
- La bitácora de 73a dice que los epoch del invitado avanzaron unos **2 s** durante la espera de pared de 60 s. Esto orienta a pausa de QEMU/anfitrión o lector; no demuestra una espera real de `accept4`. La serie cruda de 73a no está en el Workspace.
- T-028 era otro defecto: procesos dormidos sin barrido de vencimientos, con traza QMP y corrección A/B posterior. No se mezclará con T-024.
- La sonda dirigida no tiene hilo lector: usa `select/read` en el hilo principal; una reproducción ahí no puede atribuirse al lector del runner.

**Próximo paso:** suite completa con los diagnósticos nuevos del runner y preparación de diagnóstico de invitado/epoch en la sonda. No hay cierre ni corrección.

## Instrumentación de timeout preparada (sin nueva pasada QEMU todavía)

- La sonda conserva ahora, sólo si `accept4` supera el plazo: estado de QEMU, `select()` no destructivo del pipe, modo de lectura síncrona y solicitud `^]` de `[VOLCADO-SMP]`.
- Cada intercambio con TLS registra el último `epoch=` del invitado y su delta respecto al anterior. Así, una llegada tardía podrá contrastar espera de pared con avance del invitado. Estos datos son diagnóstico; `accept_dentro_plazo` y el veredicto FAIL no cambian.
- El volcado se solicita sin una espera intermedia que distorsione la medida tardía. La llegada de `accept4` sigue midiéndose durante la misma ventana de diagnóstico.
- Controles de arnés **5/5 OK**, `py_compile` y `git diff --check` correctos. La llegada a 62 s sigue siendo FAIL y ahora exige además la presencia del diagnóstico.
- Suite completa lanzada sobre BIOS `108408fa…` con el runner instrumentado; salida persistente `evidencias/t024/suite-completa-1.log`. Resultado aún desconocido. La VM usa la copia externa anterior a estos últimos cambios de la sonda, que no alteran kernel ni runner.

**Próximo paso:** esperar la suite y conservar cualquier `[DEBUG TRANSPORTE]`, QMP o fallo con su contexto. No lanzar otra VM ni compilar en paralelo.

## Diagnóstico del lector completado en el runner

- `_diagnostico_transporte()` imprime ahora también una pila acotada del hilo lector en el momento del FAIL. Permite distinguir `os.read`, espera del cerrojo del log y escritura bloqueada de stdout; `lector_vivo=true` por sí solo no las distinguía.
- Nuevo `scripts/test_diagnostico_t024.py`: comprueba que la pila se emite y que el pipe sigue conteniendo el byte después del `select()` diagnóstico. No lanza QEMU ni simula una pasada del invitado.
- Controles combinados de diagnóstico/sonda: **6/6 OK**; compilación de los dos scripts de runner/diagnóstico y `diff --check` correctos.
- La suite en curso sigue usando la copia externa previa a esta mejora. La prueba `Servidor TCP/IPv6: accept4() ... [::1]` ya aparece **PASS** en su log, sin `[DEBUG TRANSPORTE]`; el resultado total todavía no existe.

**Próximo paso:** dejar terminar la suite, copiar el runner mejorado a la siguiente copia de ejecución y hacer `check_repo` sin otra VM activa.

## Revisión estática del plazo (sin cambiar el núcleo)

- `kernel/src/net/socket.rs`: `socket_accept_impl` llama `tcp_wait_accept(l, 1000)`; a 100 Hz son **10 s** por intento.
- `kernel/src/net/tcp.rs`: ese bucle termina al aceptar o al superar esos 1000 ticks. Su `RTO_MAX=6000` (60 s) pertenece a retransmisiones TCP, no al plazo de `accept`; su sola existencia no explica esta pausa.
- `userland/bin/httpd/src/main.rs`: ante `-EAGAIN`, el servidor reintenta sólo hasta `espera_s` (20 s en este camino) y entonces imprime `[HTTPD-TLS] sin conexiones en 20 s`.
- Por tanto, **60 s de silencio seguidos de un accept correcto no son un plazo normal de este código**. Una espera real de ese tipo implicaría además reloj/despertar detenido; la evidencia histórica de sólo ~2 s de epoch hace más plausible pausa de QEMU/anfitrión o transporte del runner. Todavía no hay datos para elegir entre esas dos ni para afirmar una corrección.

**Próximo paso:** conservar el resultado de la suite. Si vuelve, la pila del lector + pipe + QMP del runner y epoch/volcado de la sonda son la evidencia decisiva.

## Pasada completa detenida tras obtener el contexto T-024

- La aserción exacta `Servidor TCP/IPv6: accept4() ... [::1]` pasó con la configuración completa del runner; no hubo `[DEBUG TRANSPORTE]` ni fallo asociado.
- La ejecución se detuvo deliberadamente en T-009/Python, después de **821 líneas PASS y 0 FAIL**, porque T-024 ocurre al inicio y las instalaciones posteriores no aportan contexto a esa aserción. No hay `TOTAL:` y **no se contabiliza como suite completa ni como recertificación**.
- Log persistente `suite-completa-1.log`, SHA-256 `909c0377e4a76ae871931afbd31d882ff12213004fc46558faa23139c54f39c2`.
- El runner externo ya se sincronizó con la pila de lector mejorada. No queda QEMU activo.

**Próximo paso:** repeticiones dirigidas de la sección Terminal Built-in/red con el runner completo. Se evaluarán sólo sus aserciones activas; el RC global de `--solo` no se usará como certificación.

## Tres dirigidas con runner completo

- `dirigida-terminal-{1,2,3}.log`: la aserción exacta `accept4` IPv6 pasó en las tres, sin `[DEBUG TRANSPORTE]` ni `[DEBUG LECTOR PILA]` (no hubo FAIL que los activara).
- Cada sección activa llegó a **70/70 antes del cierre**. Los tres resúmenes parciales fueron 79/82 por las mismas dependencias de cierre de secciones omitidas; RC 1 deliberado de `--solo`. No son regresiones ni suites completas.
- SHA-256: `0c8ebf0617593321c153b439df0875a6404cc54239f31afc09e8f982df4f8053`, `fdb19541bb7466ef876d9614c2ce2ac44481f9ad970f92fbac747ba34680cb5e`, `a1869411a8216f822e25b0f0e5032fba172b7a2ae9bc9b58798467ddea6d1e95`.
- Acumulado: **37/37** intercambios aislados y **4/4** observaciones de la aserción con runner completo. Sigue sin reproducirse; no se afirma reparación.

**Próximo paso:** tanda corta con la sonda actualizada para validar los campos epoch en QEMU real y luego comprobaciones de anfitrión sin VM activa.

## Validación de la instrumentación y cierre de esta iteración

- `sonda-5-instrumented`: **5/5 PASS**, RC 0; `accept4` entre 1,552 y 1,574 s. Los epoch del invitado avanzaron 1–2 s por intercambio, coherentes con el tiempo de pared, y quedaron en el JSON.
- Acumulado final de esta investigación: **42/42 intercambios aislados** (incluye dos pasadas iniciales válidas) y **4/4 observaciones de la aserción con runner completo**. Cero llegadas tardías; no se activó el volcado de timeout porque no hubo timeout.
- `check_repo.py`: **292 pruebas OK, 4 skips**, auditoría de 4 913 bloques con 0 hallazgos, changelog y 28 documentos enlazados correctos. Log `host-post.log`, SHA-256 `4585673d6d779aea0f7dae26a04d476ddff13dc473760db5d0b0874748c04ceb`.
- `git diff --check` PASS; no queda QEMU, build ni sonda activa.

**Conclusión acotada:** no hay base para cambiar `accept4`, TCP o los plazos. El silencio histórico no corresponde a un temporizador normal de 60 s en este camino y sus ~2 s de epoch orientan a anfitrión/QEMU o transporte, pero faltan datos para elegir. T-024 permanece PENDIENTE; la instrumentación necesaria para la próxima recurrencia queda lista. El siguiente frente de mantenimiento será T-019, sin arrastrar una afirmación de cierre.

## Nueva observación completa y control de causalidad (tras cerrar T-019)

- La suite completa de T-019 (`evidencias/t019/suite-final.log`, 3857/3857) incluyó la aserción exacta IPv6 sin timeout ni diagnóstico de fallo. Es la **5/5** con runner completo; los 42 intercambios aislados espontáneos anteriores no se inflan con esta cifra ni con las pausas inducidas.
- La sonda admite ahora `--pausa-qemu-iter`/`--pausa-qemu-s`: SIGSTOP/SIGCONT tras lanzar el servidor y antes del accept. Controles de sonda/diagnóstico **8/8**, incluidos stop+cont y la comprobación de que la pausa consume el plazo.
- Un reinicio borró imagen y toolchain antes del primer intento; el log de copia fallida se conserva y no cuenta como ejecución. Nueva build limpia **134 s, RC 0**: BIOS `32c7c3092db020a103dfec5fa955b8fc261f87f38e70f5594a4375ed05d7a85c`, UEFI `a9bbbfb712a0f955b6c1a3789c8e5c4e8c56261079b0e146748ed3b32520f09d`, kernel `84db0647023a8dd3a3438a278f32cff07fb7f855a9a7f6702fd8456e23c19c4d`.
- La v1 de la pausa mostró que `accept_s` empezaba después de la inyección; se corrigió el arnés y se preservaron sus artefactos, sin reutilizar esa cifra como medida final. En v2, pausa real **5,000 s**: iteración normal `accept_s=1,577`; iteración pausada `accept_s=5,132`, `total_s=5,257`, RC 0. Ambas quedan etiquetadas `pausa_inducida_no_espontanea=true`.
- Control negativo con timeout 3 s y pausa 5 s: la primera iteración pasó a 1,801 s; la pausada registró `accept_s=6,608`, `accept_tardio=true`, **ok=false y RC 2**, aunque HTTP/resumen/prompt llegaron después. `qemu_vivo=true`, `pipe_con_datos=true`, volcado solicitado y `[VOLCADO-SMP]` observado. Esto valida que una llegada tardía no se convierte en PASS.
- En las ejecuciones inducidas, `guest_delta_s` fue 6/6/7 s, comparable al tiempo de pared: al reanudar QEMU pueden recuperarse ticks del PIT. Por tanto, **epoch que avanza no prueba por sí solo un atasco del lector**, y un epoch bajo tampoco se usará como prueba única de pausa del anfitrión. Hay que combinar pipe/pila/QMP/bytes y epoch.
- Host posterior: **294 OK/4 skips**, auditoría sin hallazgos, changelog y enlaces correctos antes y después de esta documentación (`host-pausa-pre-doc.log`, `host-pausa.log`). T-024 permanece PENDIENTE; no se modificaron kernel, TCP, `accept4` ni los plazos de producción.

**Próximo paso:** conservar esta instrumentación y, en una recurrencia espontánea, comparar todos los canales. No repetir una demora inducida como si fuera la histórica ni cerrar por acumular pasadas verdes.

## Telemetría en PASS y campaña bajo carga CPU

- `execute_and_verify` tiene ahora un hook opcional sólo para el accept IPv6 de T-024. Mide pared en el momento del PASS, bytes de la orden, deltas de lecturas/bytes del hilo lector y su edad; después del prompt añade el epoch de TLS. No cambia patrón, reintento, plazo ni veredicto. Controles combinados **10/10**.
- Otro reinicio borró `/var/tmp` antes de la dirigida; no hubo resultado que contar. Nueva build limpia **127 s, RC 0**: BIOS `26e1f14c591c599755e5d7e224f146c8d73a005337b71bc1095af24fe858ab3b`, UEFI `83d90ee5975882773c8fb581248926c051b678051ba562fcfc9e87ab588d462a`, kernel `84db0647023a8dd3a3438a278f32cff07fb7f855a9a7f6702fd8456e23c19c4d`.
- Dirigida normal con runner completo: `[T024-ACCEPT] pared=1,560 s`, 2190 bytes, +208 lecturas, edad del lector 0,006 s; `[T024-EPOCH] epoch=1793763076`. Aserción PASS. El resumen `--solo` fue 79/82 por las mismas dependencias de cierre omitidas y no certifica una suite.
- Campaña acotada con un trabajador CPU del anfitrión y sin presión de memoria: tres ejecuciones de 183/182/184 s. Accept **1,557 / 1,557 / 1,559 s**, todas PASS, con epoch y telemetría del lector. Ningún timeout ni valor atípico; logs `telemetria-carga-{1,2,3}.log` y resumen/hash propios.
- Acumulado: **9/9 observaciones de la aserción con runner completo** (incluye dirigidas, la suite completa y estas tres bajo carga; no son nueve suites) y 42/42 intercambios aislados previos. No hay reproducción natural ni base para modificar kernel/plazos.
- Host final tras documentar: **296 OK/4 skips**, auditoría sin hallazgos, changelog y enlaces correctos (`host-telemetria.log`; medición previa en `host-telemetria-pre-doc.log`). T-024 permanece PENDIENTE.

**Conclusión de esta iteración:** la próxima suite completa ya registrará la latencia aunque pase. No se justifica otra tanda idéntica; el trabajo abierto de T-024 queda preparado para una recurrencia y los demás tickets abiertos (T-006, T-008, T-009, T-010) se abordan por separado.

## Vigilante de pausas: los cinco canales en el momento, no al fallar (12-11-2026)

**Por qué.** Todo lo instrumentado hasta ahora se volcaba **al fallar**. Eso llega tarde: a los
60 s el invitado ya se ha recuperado, el pipe vuelve a tener datos y el volcado sale limpio.
La única forma de distinguir las dos hipótesis vivas —QEMU/anfitrión parado frente a hilo
lector atascado— es muestrear **mientras** dura el silencio.

**Qué hace.** Un hilo de fondo (`_vigilar_pausas`) comprueba cada 0,5 s cuánto lleva el
lector sin recibir bytes. Si supera 4 s (umbral: una prueba normal no calla tanto), y no
había ya una pausa abierta con los mismos bytes acumulados, emite una marca con los cinco
canales del ticket **en el mismo instante**:

| Canal | De dónde sale |
|---|---|
| bytes y lecturas | contadores del lector, con su marca de tiempo |
| pipe | `_diagnostico_transporte()`: `select()` sin consumir y `pipe_con_datos` |
| pila del lector | `sys._current_frames()` sobre el hilo lector |
| QMP | `query-status` (nunca `stop`: parar la VM falsearía justo lo que se mide) |
| reloj | TSC del invitado por `info registers`, frente a 1,000 s de pared del anfitrión |

**El discriminante.** Dos marcas separadas 1 s:

- TSC del invitado **parado** y anfitrión avanzando → el que no corre es QEMU o la vCPU.
- TSC del invitado **avanzando** y pipe quieto → el invitado está vivo y el que no lee es el
  lector del anfitrión.
- `query-status` = `paused` → alguien paró la VM desde fuera.

**Lo que no se usa.** El `epoch` que imprime el invitado no sirve como discriminante por sí
solo: el control con SIGSTOP/SIGCONT ya demostró que el PIT recupera ticks al reanudar, así
que un epoch que avanza no identifica al lector. Por eso el reloj se lee del TSC, no del
invitado.

**Cierre de la pausa.** Cuando vuelven los bytes se emite `[T024-PAUSA-FIN] duro=<s>`. Una
prueba que **pase** después de 20 s de silencio deja de ser un PASS indistinguible de uno
normal: queda la cifra real en el log, aunque no cambie el veredicto.

**Control negativo verificado (antes de la suite):** con el pipe mudo 6 s, el vigilante
dispara una sola vez (no repite mientras los bytes no cambien), invoca el diagnóstico de
transporte y, al reanudarse el flujo, informa `duro=8.5s`.

## Primera reproducción espontánea: la pausa es trabajo del invitado (12-11-2026)

El vigilante nuevo corre la **suite completa** (`suite_t024_v1.log`) y aparecen 25 marcas de
pausa que antes eran invisibles. La mayor: **135,1 s**. Cifras medidas:

| Prueba | Pared | Pausa interna observada |
|---|---|---|
| `pkg add gcc musl-dev` (15 paquetes) | **230,7 s** | **135,1 s** |
| `pkg add tcc tcc-libs-static musl-dev` | 38,4 s | 11,4 s |
| Bloque T-002 (índices + firmas) | — | 7,0 / 5,8 / 12,4 s |
| `accept4` IPv6 del ticket | **1,55 s** | — |

**Los cinco canales, en el momento de la pausa de 135 s:**

- `pipe_con_datos=no`, lector **vivo**, lecturas y bytes **sin cambiar**;
- `query-status` = `running`;
- RIP del invitado **cambiando** entre las dos marcas (verificado contra la VM real:
  `RIP ffffffff802b4a69 → ffffffff802e823a` con el pipe mudo);
- QEMU al **91 % de CPU** durante el silencio.

**Veredicto:** no hay pausa de QEMU ni lector atascado. El invitado está **ejecutando**
—descarga y descomprime paquetes— y simplemente no escribe en el puerto serie. El silencio
es del *programa*, no del *transporte*.

**Por qué esto explica el testigo original.** Esa prueba apareció con el plazo de 60 s
agotado mientras `[HTTPD-TLS] conexion TCP aceptada de [::1]:` llegaba **tarde pero llegaba**,
y las comprobaciones siguientes sobre la misma salida pasaban. Eso es exactamente lo que
produce un `pkg add` de 230 s delante: el testigo cae, por orden de la suite, junto al bloque
`pkg`; la línea aparece después del plazo y el resto de la salida ya está en el log cuando se
evalúa. La latencia propia del `accept4` es 1,55 s en todas las mediciones, incluidas las
campañas bajo carga.

**Consecuencia para el arnés, sin tocar el núcleo:** el arnés trataba un silencio de serie como
si el transporte estuviera roto. La pausa queda ahora **fechada y cuantificada** en cada pasada,
y `[T024-PAUSA-FIN]` deja la duración real incluso cuando la prueba pasa.

**Corrección de alcance (importante).** Lo anterior explica los silencios medidos *durante
cargas de `pkg` y compilación*, que es donde aparecen todos los grandes. **No** explica el
testigo original de la suite 73a: esa aserción está al principio de la suite, con la red recién
arrancada, y en la corrida de cierre cae en la línea 54 del log sin una sola pausa previa. Ese
caso concreto sigue sin reproducirse y **no queda atribuido**; se deja instrumentado para la
próxima vez. Escribir lo contrario sería vender como causa lo que solo es un modo de fallo.

## Suite completa de cierre (12-11-2026)

`suite_t024_v1.log`: **TOTAL 3857 | PASSED 3857 | FAILED 0**, con el vigilante activo de
principio a fin.

- **120 marcas `[T024-PAUSA]`**, 119 cierres (el último silencio coincide con el final de la
  suite y no llega a cerrarse), y ninguna convertida en fallo.
- Mayores silencios: **216,2 s** · 161,2 s · 135,1 s · 118,5 s · 76,3 s.
- `accept4` IPv6: `accept_pared=1,606 s`, dentro de la banda ya observada.
- En cada uno de los silencios grandes: `pipe_con_datos=no`, `lector_vivo=True`,
  `qemu=running`, RIP cambiando entre las dos marcas y QEMU al 91-97 % de CPU.

**Para quien lo lea después:** un silencio de serie en esta suite no significa que el
transporte esté roto. Antes de abrir un ticket por una prueba que «no llegó a tiempo», mirar
`[T024-PAUSA-FIN]`: si la duración cubre el plazo, el que llegó tarde fue el programa.
