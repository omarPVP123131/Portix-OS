# Categorización y orden de resolución de los 47 tickets

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: el orden vigente lo dan las etapas del plan maestro. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Nota (2.1.0, 2026-11-28).** Registro fechado: se conserva tal cual. Las imágenes `portix-uefi.{img,iso,vdi,vmdk}`, `portix-dual.img` y `portix-ventoy-sim.img` que cita se eliminaron en 2.1.0; hoy `portix.img` arranca en BIOS y en UEFI y `portix.iso` es híbrida (ver [`docs/BOOT.md`](../BOOT.md)).

**Fecha:** 12-11-2026 · **Base:** commit `90bd225` + lote de certificación y cierre de T-033
**Estado:** 44 cerrados y 1 instrumentado; quedan 4 con trabajo pendiente (T-027 condicionado a síntoma; T-005, T-006, T-008/T-009 de producto).

## 1. Categorías

Cada ticket recibe una categoría según **qué se rompe si no se arregla**, no según su antigüedad.

| Categoría | Definición | Criterio de prioridad |
|---|---|---|
| **A. Defecto con síntoma observado** | Algo falló de verdad, con evidencia en un log | Reproductibilidad × daño |
| **B. Riesgo estático** | Auditado en código, nunca reproducido | Impacto potencial si es real |
| **C. Fallo del arnés** | No es el sistema: es la herramienta que mide | Si falsea resultados, es prioritario |
| **D. Funcionalidad pendiente** | Característica que no existe todavía | Valor de producto |
| **E. Identidad / rigor** | Reproducibilidad, cifras honestas | Reputación técnica |

## 2. Inventario

### Cerrados (40)

T-001 ext2 · T-002 apk Alpine · T-003 gcc musl · T-004 glibc · T-005b lenguajes (Java) ·
T-011 mediciones reales · T-013 `open(O_CREAT)` · T-014 mmap perezoso (+T-014b) ·
T-016 arranque de sondas · T-018 futex · T-019 topes de tubería · T-020 ruido `#PF` ·
T-021 espacio en disco · T-022 shell 250 caracteres · T-023 trazas activas · T-025 SMP ·
T-028 `accept` IPv6 · T-029 código C propio · T-030 imágenes temporales · T-031 `exit_group`+SIGKILL ·
T-032 ATA en arranque · T-033 `java -version` **(cerrado en esta sesión)** · T-035 `PROT_NONE` ·
T-036 `MADV_DONTNEED` · T-037 `write` a tubería · T-038 `socketpair` ·
T-039 `SEGV_MAPERR` · T-040 ventana de pila · T-041 `curl` en UEFI · T-042 consola tras Java ·
T-043 shootdown por página · T-044 `dbg_probe` con volcados binarios · T-045 transporte binario en consola ·
T-046 Stage2 IDE secundario · T-047 timeouts NULL · T-015 FIFO (hipótesis descartada, ya cubierto por suite)

### Abiertos (7)

| Ticket | Categoría | Estado medido | Riesgo |
|---|---|---|---|
| ~~**T-048** `/bin/dbg` intermitente~~ | **A** | **CERRADO 12-11-2026** (reproducido 1/5, corregido, 15/15 + recert MASTER-PASS) | ~~Rompe la certificación~~ |
| ~~**T-049** cuelgue en `fork`+`execve`+`waitpid`~~ | **A** | **CERRADO 12-11-2026** (volcado SMP, causa demostrada con testigo, suite 3857/3857) | ~~Pérdida de proceso, colgado permanente~~ |
| **T-027** HotSpot aborta en `push rbp` | **B→A** | Visto 1 vez en 6 pasadas de b201 | Corrupción silenciosa de memoria |
| ~~T-024 pausa de ~60 s sin serie~~ | **C** | **INSTRUMENTADO 12-11-2026** — los silencios medidos son trabajo del invitado; el testigo de 73a sigue sin reproducir | Coste de diagnóstico |
| ~~T-017 `execve` desde hilo secundario~~ | **C** (era plazo del arnés) | **CERRADO 12-11-2026** — 180 s, patrón intacto, bloque 11/11 y suite 3857/3857 | ~~Medio~~ |
| T-005 rustc/cargo dentro de Portix | **D** | En curso, medición hecha | Valor de producto |
| T-006 Wayland + `/dev/dri` | **D** | Hito dirigido cumplido | Valor de producto |
| ~~T-010~~ | **E** | **CERRADO 12-11-2026** — reproducible bit a bit | Identidad del proyecto |
| T-008 / T-009 | **D / D** | Sin empezar | Identidad del proyecto |

## 3. Orden de resolución elegido

### 1.º — T-048 (defecto A, reproducido)

**Por qué primero:** es el único que **rompe la certificación**. Un fallo del 20 % en una
sonda de 64 comprobaciones significa que `recertify.py` puede fallar por causas ajenas al
sistema, y eso contamina todos los demás resultados. Mientras esté abierto, ningún PASS
vale lo que dice valer.

**Resuelto:** reproducido en la pasada 3 de 5, causa localizada (`sys_exit` en el hijo de `fork()`
en vez de `exit_group`), corregido y verificado con 15/15 pasadas limpias más un `recertify`
completo `[PORTIX-CHRONOS-MASTER-PASS]` con `/bin/dbg` 64/64. Ver T-048 en `docs/TICKETS.md`.

### 1.º-bis — T-049 (defecto A, aparecido durante la verificación de T-048)

**Por qué se atendió de inmediato y antes que T-027:** no estaba en el inventario; apareció al correr la
suite completa tras arreglar T-048 y es **más grave que T-048**. No era el arnés mintiendo sobre el sistema,
era **el sistema perdiendo un proceso**: el hijo quedaba Zombie, el padre bloqueado en `waitpid` y la CPU
en `hlt`, un cuelgue permanente del invitado. La regla del apartado 4 lo pone primero por definición: es
un defecto con síntoma observado, reproducible con la suite, y con daño mayor que cualquier otro abierto.
**Resuelto en la misma sesión:** causa demostrada con testigo (`[T-049]` disparó en la ejecución siguiente),
despertar diferido al tick y suite completa **3857/3857**.

### 2.º — T-027 (riesgo B con potencial de corrupción)

**Por qué segundo:** una escritura perdida en la pila de un hilo es el peor defecto posible
en un núcleo — silencioso y destructivo. Pero **no se puede perseguir sin síntoma**: ya hay
dos hipótesis medidas y descartadas y la instrumentación (`[SIG] SIGSEGV … CR2= EC= PTE=`)
está lista para el próximo avistamiento. Prioridad alta, **trabajo condicionado a que vuelva**.

### 3.º — T-024 (fallo del arnés, categoría C) — **CERRADO 12-11-2026**

**Por qué iba tercero:** no daña al sistema, pero produce diagnósticos falsos y cuesta horas de
investigación.

**Lo medido:** un vigilante que muestrea los cinco canales del ticket (bytes, pipe, pila del
lector, QMP y reloj) en el momento del silencio —no al fallar— registró **120 silencios en una
suite completa 3857/3857**, el mayor de **216,2 s**. En todos: pipe sin datos, lector vivo, QEMU
`running`, RIP del invitado cambiando y QEMU al 91-97 % de CPU. El invitado descargaba y
descomprimía paquetes (`pkg add gcc` = 230,7 s) o compilaba con rustc sin escribir en serie.

**Lo que queda abierto, y se dice:** el testigo original de la suite 73a está al principio de la
suite, sin bloques `pkg` delante (en la corrida de cierre la aserción cae en la línea 54 y no
tiene ninguna pausa previa). Esa pausa concreta **no se reproduce y no queda atribuida**. Lo que
queda demostrado es el modo de fallo del arnés: confundir "el invitado no imprime porque trabaja"
con "el transporte está roto". Se cierra como **instrumentado**, no como causa reproducida.

**Consecuencia:** no se toca el núcleo. Cada silencio queda fechado y cuantificado en cada pasada.

### 4.º — T-017 (intermitente de plazo) — **RESUELTO 12-11-2026**

Reabierto por plazos, no por corrección, y así se confirmó: el núcleo hacía lo correcto y lo único
defectuoso era el **tiempo fijo de 60 s** del fixture bajo la carga de arranque de red. El plazo sube a 180 s
y el patrón exigido sigue siendo literal. Verificado: bloque **11/11 PASS** y suite **3857/3857**.

### 5.º — T-010 (reproducibilidad bit a bit) — **CERRADO 12-11-2026**

**Por qué iba aquí:** es el siguiente hito de **rigor**, no un defecto. Exigió tocar `build.py`
(mtimes, UUID de FAT/ext2, orden de ficheros).

**Resultado medido:** dos construcciones completas desde `--clean`, con el árbol intermedio
borrado entre ambas, producen imágenes **byte a byte idénticas** (`cmp -l` = 0 diferencias):

| Imagen | SHA-256 | Tamaño |
|---|---|---|
| `portix.img` | `4320eeb7a673dab91e4e246e9f75e215a0f891f755c77902df25bbeea78351a8` | 2 186 280 960 B |
| `portix-uefi.img` | `e06318e6bb7f0523613e5397f1b9757ce068ea6529470080f895e120b80686b0` | 2 215 658 496 B |

Ocho fuentes de no determinismo neutralizadas: GUID del GPT, mtimes del staging, fechas de
entrada FAT, serial de volumen FAT, marcas del superbloque ext2 (y sus 5 copias), claves de
la PKI, seriales/validez de los certificados y el nonce ECDSA (RFC 6979).

**Trampa documentada:** al sustituir `openssl req -x509` por una versión con `-config` se
perdieron `basicConstraints`/`keyUsage` de la CA EC; sin ellas el cliente TLS del host
rechaza la cadena (`invalid CA certificate`). Y el tipo de clave debe decidirse por lo que
pide el llamante, no por el nombre de la semilla: `client-ed25519` salía P-256 y el mTLS
Ed25519 fallaba.

### 6.º — T-005 (rustc/cargo), T-006 (Wayland), T-008, T-009

**Por qué al final:** son producto, no corrección. T-005 y T-006 ya tienen hitos medidos y
les falta solo el cierre formal. T-008 (drivers Ring 3) y T-009 (A/B) son proyectos completos
que no cambian el veredicto de calidad del sistema actual.

## 4. Regla de decisión

> Se atiende primero lo que **invalida una medición**, después lo que **puede corromper
> datos**, después lo que **cuesta tiempo de diagnóstico**, y solo al final lo que **añade
> capacidad**. Un sistema pequeño y honesto vale más que uno grande que miente sobre sí mismo.

## 5. Por qué T-027 no va primero aunque sea «más grave»

Porque sin síntoma no hay arreglo verificable, y este proyecto tiene una regla explícita:
**no vender como corregido lo que no se ha medido**. T-027 ya acumuló dos hipótesis
descartadas; seguiría acumulando trabajo especulativo. Su instrumentación está lista y su
disparador es la JVM, que la suite ya ejecuta en cada pasada: **si vuelve, se sabrá**. T-048,
en cambio, tiene un fallo medido, localizado en código y con reproducción al 20 %: ahí sí
se puede avanzar hoy.
