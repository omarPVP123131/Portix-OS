# RFC-0012 · Modelo de dos ABI: un solo sistema para el usuario

- **Estado:** Aprobada (revisada el 2026-12-07: §5.1 pasa a «semántica propia por dentro; la de Linux se garantiza en la frontera»). §6 lo concreta RFC-0009
- **Etapa:** A (personalidad, RFC-0005) y F (armonía)
- **Depende de:** RFC-0002
- **Tickets:** T-058, T-118, T-119, T-120, T-121, T-152
- **Sustituye / absorbe:** `docs/MODELO_DOS_ABIS.md`, absorbido íntegro abajo (T-052)
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Un solo sistema con dos ABI (Linux y nativa) sobre los mismos objetos. Por dentro la semántica es propia; la de Linux se garantiza en la frontera. Cada proceso tiene su personalidad.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: `docs/MODELO_DOS_ABIS.md`, absorbido íntegro abajo con T-052.

## Decisión vigente

Partes A y B del modelo (texto íntegro en la sección siguiente): el usuario ve un solo sistema (un nombre, un programa;
una terminal; una forma de instalar; errores legibles). Cada proceso tiene una personalidad
fijada en `execve`. Una puerta por personalidad. Núcleo común. Árbol `/portix` y *merged /usr*.
Pruebas de armonía (§9). Reglas de rendimiento (§6).

## Texto del modelo (absorbido de `MODELO_DOS_ABIS.md`)

Texto íntegro del modelo aprobado (`docs/historico/MODELO_DOS_ABIS.md`). Incluye el cambio de §5.1 y
notas donde el plan maestro lo ha superado. Los números de sección (§) son los originales.

Portix ejecuta dos tipos de programa: los **nativos** (escritos para Portix) y los de **Linux**
(Debian, sin modificar). Eso es un detalle interno. La parte A dice lo que ve quien usa Portix; la
parte B, cómo se consigue por dentro.

### Identidad (aprobada el 2026-11-29)

> **Portix es el sistema del desarrollador: rápido y mínimo, con herramientas propias que trabajan
> en equipo con el software de Linux.**

Portix no se define como «un Linux»: se define por su propósito. Se apoya en tres pilares:

| Pilar | Qué es |
|---|---|
| Núcleo compatible y muy rápido | El software de Linux funciona sin modificar, y mejor que en Linux en arranque y consumo *(objetivo, no hecho: no se publica «más rápido que Linux» sin mediciones con las mitigaciones activas; RFC-0007, RFC-0013)*. La compatibilidad se publica con una cifra medida (LTP y catálogo de paquetes probados), no se promete implícitamente |
| Herramientas propias | Lo que Linux no da de serie: `pkg` como puerta única al software de cualquier distribución, entornos por proyecto, perfiles, actualizaciones A/B, el escritorio y, más adelante, un lenguaje propio con su compilador |
| Para quién | Desarrolladores primero; servidores mínimos después, con el mismo sistema |

**Regla que une los tres pilares: lo propio y lo de Linux cooperan a través de interfaces estándar
(ficheros, tuberías, código C, ELF, DWARF) y nunca se mezclan dentro de un proceso.** Ejemplo
de referencia: el compilador propio (`pxc`, nativo) traduce su lenguaje a C con directivas `#line` y
lanza el `gcc` de Debian (Linux, sin modificar) para optimizar y generar el binario. Para el usuario
es una sola orden; por dentro, un programa nativo ejecuta uno de Linux a través de la frontera de la
sección 3. El lenguaje se define más adelante; un prototipo mínimo de `pxc` es la prueba de
armonía de la v2.5.0.

**Compatibilidad en dos niveles.** Nivel 1: la personalidad Linux del núcleo (la vía rápida, que crece
guiada por LTP, el catálogo y el modo `watch`). Nivel 2, futuro y opcional: una máquina virtual
ligera con un núcleo Linux real para lo que el nivel 1 todavía no cubra. Software de otras
distribuciones (Alpine, Arch, Ubuntu): cada una en su propia raíz, detrás de `pkg`, con su lista de
paquetes verificados en la CI y aviso antes de instalar uno no verificado.

**Objetivo que manda sobre todo lo demás:** Portix debe estar entre los sistemas más rápidos y
ligeros que existen, pensado primero para desarrollo y después para servidores mínimos. Cada regla
de este documento se juzga también por lo que cuesta en tiempo, memoria y disco, y ese coste se
**mide**, no se supone (sección 6).

---

# Parte A — Para quien usa Portix

**El usuario ve un solo sistema.** Nunca necesita saber si un programa es nativo o de Linux, igual
que en un Mac con Apple Silicon nadie piensa en Rosetta.

1. **Un nombre, un programa.** No hay dos `cat` ni prefijos que recordar. Si una orden existe en los
   dos mundos, la del usuario es la de Linux (GNU), que es la más completa; la nativa repetida deja de
   ser una orden del usuario y queda sólo para las pruebas internas.
2. **Una sola terminal.** El icono **Terminal** abre bash. Todo lo que hoy sólo existe en la terminal
   integrada (`instalar`, `persistencia`, `dmesg`, `depuracion`…) pasa a ser un programa normal que
   funciona desde bash. La terminal integrada se queda como **consola de recuperación**, fuera del
   escritorio, para cuando algo falla.
3. **Una sola forma de instalar.** `pkg install <nombre>` o la tienda, venga el programa de Debian o
   sea nativo.
4. **Todo se abre igual.** Doble clic, menú o terminal; las ventanas nativas y las de Linux comparten
   escritorio, portapapeles y lista de ventanas, sin marcas que las distingan.
5. **Errores que se entienden.** Si algo no puede ejecutarse, el mensaje dice por qué en palabras
   («Este programa es para Linux de 32 bits, que Portix no admite»), no un código como `ENOSYS`.
6. **La guía de usuario no habla de ABI.** Este documento y la referencia de syscalls son para
   desarrollo.
7. **Rápido y ligero se nota.** Arranque en pocos segundos, poca memoria en reposo y nada
   ejecutándose que el usuario no haya pedido. Quien sólo quiere un servidor no carga un escritorio.

---

# Parte B — Para quien desarrolla Portix

### 1. Qué hay hoy y por qué no basta

| Hoy | Problema |
|---|---|
| La ABI se elige **en cada syscall** por la instrucción: `int 0x80` = nativa, `syscall` = Linux. | Un binario de Debian que ejecute `int 0x80` entra en la ABI nativa sin que nadie lo note. |
| Los nativos se instalan en `/bin` (`cat`, `grep`, `ls`, `df`, `chmod`, `curl`…) y los de Debian en `/usr/bin`; `PATH=/bin:/usr/bin`. | El mismo nombre es dos programas según cómo se lance. Debian espera `/bin → usr/bin`: `#!/bin/bash` no resuelve. |
| El escritorio tiene dos terminales (integrada y bash) con órdenes distintas. | El usuario no sabe dónde está cada cosa. |
| No hay pruebas de convivencia. | Nadie comprueba tuberías cruzadas, que uno lance al otro ni ventanas de ambos a la vez. |

Lo que **sí** está bien y se conserva: el núcleo es uno solo; las señales y los flags de `open` ya
usan los valores de Linux en las dos ABI; el userland nativo (`portix-rt`, la libc propia,
`portix-cc`) sólo entra por `int 0x80`.

### 2. Personalidad por proceso

1. Cada proceso tiene **exactamente una** personalidad: `portix` o `linux`.
2. Se decide en `execve` mirando el ELF y **no cambia** hasta el siguiente `execve`. `fork`/`clone` la heredan.
3. **Binario nativo** = ELF con una nota `PT_NOTE` de nombre `Portix`, tipo 1 y un `u32` con la
   versión de la ABI nativa (como la `.note.ABI-tag` de glibc). La añaden el `linker.ld` del userland
   y `portix-cc`. Todo ELF x86-64 **sin** esa nota es `linux`.
4. Si la nota pide una ABI nativa más nueva que la del núcleo, `execve` falla con `ENOEXEC`.
5. Visible para desarrollo: línea `Abi:` en `/proc/<pid>/status` y columna en los detalles del
   Monitor (no en la lista de ventanas: el usuario no la necesita).

### 3. La frontera: una puerta por personalidad

| Personalidad | Puerta válida | Si usa la otra |
|---|---|---|
| `portix` | `int 0x80` | `-ENOSYS` y aviso en `dmesg` (una vez por proceso) |
| `linux` | `syscall` | `-ENOSYS` y aviso en `dmesg` (una vez por proceso) |

- Rechazar en vez de traducir permite depurar (cada traza ve una sola ABI), es más seguro y deja
  evolucionar la ABI nativa sin romper Linux.
- En Linux real, `int 0x80` desde 64 bits es la ABI de **32 bits**; Portix no la ofrece, así que
  `ENOSYS` es lo correcto. Hoy, en cambio, ejecutaría llamadas nativas al azar.
- **Transición:** la v2.3.0 arranca en modo `watch` (se permite, se registra y se cuenta en
  `/proc/abi`); con la suite limpia pasa a `strict`. `abi=watch` en el arranque o
  `/etc/portix/abi` lo reactivan para depurar.

### 4. Convivencia sin mezclar

Un binario es de una ABI o de la otra. La convivencia se consigue en tres niveles:

1. **Núcleo común.** Ficheros y descriptores, tuberías, sockets, procesos, `wait`, señales, uid/gid,
   entorno y códigos de salida son **los mismos objetos** para las dos personalidades. Un nativo
   lanza a bash y bash lanza a un nativo; una tubería entre ellos funciona; `kill` cruza sin traducción.
2. **Servicios con interfaces que Linux ya entiende.** Lo propio de Portix llega a los programas
   Linux por ficheros en `/proc/portix/` y `/dev/portix/`, un socket Unix (`/run/portix/bus`) y
   protocolos Wayland, nunca por syscalls nativas.
3. **Mismo código fuente, dos binarios.** Nuestras herramientas pueden compilarse para `portix` y
   para `linux-gnu`; cada binario tiene una sola personalidad.

### 5. Reglas que evitan fallos al cruzar

Donde fallan estos diseños es en el núcleo común: un objeto creado por un mundo que el otro
interpreta distinto.

1. **Una sola representación interna con semántica propia; la semántica de Linux se garantiza en
   la frontera** (errno, señales, flags, `stat`, tiempos, permisos). La capa de Linux traduce y
   responde de que cada programa de Linux vea exactamente lo que espera. *(Revisado el 2026-12-07;
   el texto original decía «una sola representación interna, con la semántica de Linux». Ver
   Decisiones.)*
2. **El cargador prepara el proceso según el binario que arranca**, no según quién lo lanza: pila,
   `argv`, entorno y vector auxiliar con el formato de la personalidad del ELF nuevo.
3. **Programa e intérprete con la misma personalidad**: si no, `ENOEXEC`. Un script `#!` toma la de su intérprete.
4. **Todo objeto accesible por descriptor tiene una vista Linux** (`fstat`, `read`, `poll`, `close`
   válidos; un inodo anónimo con su tipo si es propio de Portix).
5. **Señales con el marco del proceso que las recibe.** Hoy ya es un `ucontext_t` de Linux para
   ambos; sólo cambia la dirección de retorno.
6. **Las trazas informan de la personalidad**: `strace`/`ptrace` leen los números de syscall según
   el proceso trazado.

### 6. Rendimiento y consumo

#### 6.1 Reglas

1. **El camino de Linux es el camino rápido.** Como el núcleo común ya usa la semántica de Linux
   (regla 5.1), una syscall de Linux va directa a la lógica real, **sin capa de traducción**. Toda
   capa nueva en ese camino necesita una medida que demuestre que no cuesta.
2. **La frontera cuesta una comparación.** La personalidad es un byte por CPU que se fija al cambiar
   de proceso; la puerta compara ese byte y nada más. Presupuesto: no medible frente a `getpid`.
3. **La ABI nativa tiene que ganarse el sitio.** Sólo existe para lo que Linux no da o para hacerlo
   más barato (por ejemplo, memoria compartida en vez de una syscall por operación). Una llamada
   nativa que duplica una de Linux sin ser más rápida no se añade.
4. **Lo que no se usa no se carga: perfiles separados como en Linux.** Hoy no hay perfiles: todo va
   siempre dentro del núcleo. Se separan en las mismas tres capas que usa Linux:

   | Capa | En Linux | En Portix |
   |---|---|---|
   | Qué se compila en el núcleo | `Kconfig` / `.config` (`defconfig`, `tinyconfig`) | *features* de Cargo agrupadas en perfiles: `build.py --profile server\|development` |
   | Qué arranca el sistema | objetivos de systemd (`multi-user.target`, `graphical.target`) | objetivo de arranque `consola` o `grafico` (línea de arranque o `/etc/portix/objetivo`); un núcleo `desarrollo` puede arrancar en `consola` |
   | Qué software trae la imagen | metapaquetes y `tasksel` de Debian | metapaquetes `portix-servidor` y `portix-escritorio` en `pkg`; una imagen por perfil |

   - **`servidor`:** sin escritorio, gráficos, audio ni apps de demostración (DOOM, Vulkan, tienda
     P2P); objetivo `consola`; red, SSH y herramientas de administración.
   - **`desarrollo`:** escritorio, terminal y toolchains; objetivo `grafico`.
   - Un perfil sólo añade o quita componentes: la ABI, el núcleo común y la suite son los mismos.
     La suite se ejecuta en los dos perfiles.
5. **Sin trabajo en reposo.** Un sistema parado no debe despertar la CPU periódicamente.
6. **Una sola copia de cada cosa.** Retirar los nativos repetidos y las tres copias de la conversión a
   `stat` reduce disco y código además de confusión.

#### 6.2 Cómo se mide (sin números no hay afirmación)

Banco de pruebas reproducible, en la misma máquina (QEMU con KVM y, más adelante, hardware real) y
comparado con un Linux mínimo (Debian y Alpine) con la misma configuración:

| Medida | Qué dice |
|---|---|
| Tiempo de arranque hasta shell | lo que espera el usuario |
| Memoria usada en reposo (perfil servidor y desarrollo) | consumo mínimo real |
| Tamaño de imagen y de núcleo | disco y descarga |
| Latencia de `getpid`, `read` de 1 byte y `clock_gettime` | coste de entrar al núcleo y de la frontera |
| `fork`+`exec`+`wait` y cambio de contexto | coste de lanzar procesos (compilar es esto) |
| Tubería y `read`/`write` de ficheros (MB/s) | E/S del día a día |
| Compilar un proyecto de referencia | lo que de verdad nota un desarrollador |
| Peticiones por segundo de un servidor HTTP mínimo | perfil servidor |

La CI guarda los resultados de cada versión y **falla si una medida empeora más de un umbral**
(p. ej. 5 %). En la documentación no se publican comparaciones sin la tabla, la máquina y el
método, como ya pide el `ROADMAP.md`.

#### 6.3 Mejoras ya identificadas en el código

| Hallazgo | Efecto | Mejora |
|---|---|---|
| ~~Sin vDSO (`AT_SYSINFO_EHDR` = 0)~~ hecho en la 2.2.0 | cada `clock_gettime`/`gettimeofday` de Linux entraba al núcleo | página vDSO con la hora: sin syscall (`kernel/src/time/vdso.rs`) |
| Temporizador fijo a 100 Hz | despierta la CPU 100 veces por segundo en reposo y limita la resolución a 10 ms | núcleo sin tick en reposo (*tickless*) con temporizador de alta resolución |
| Sin perfiles de compilación | el servidor carga escritorio, gráficos y demos | perfiles `servidor` y `desarrollo` (regla 6.1-4) |
| La ISO necesita ~256 MB de RAM para cargar la raíz | consumo alto en el arranque en vivo | raíz comprimida o leída bajo demanda |

### 7. Árbol de ficheros (invisible para el usuario)

| Ruta | Contenido |
|---|---|
| `/usr/bin`, `/usr/sbin`, `/usr/lib` | Linux (Debian), FHS estándar |
| `/bin`, `/sbin`, `/lib`, `/lib64` | enlaces a `usr/…` (*merged /usr*, como Debian) |
| `/portix/bin` | órdenes nativas del usuario que **no** existen en Linux (`pkg`, `dmesg`, `instalar`…), al final del `PATH` |
| `/portix/apps/<app>/` | aplicaciones nativas del escritorio |
| `/portix/lib`, `/portix/share` | bibliotecas, cargador (`ld-portix.so`) y datos nativos |
| `/portix/lib/pruebas` | nativos que repiten una orden de GNU (`cat`, `ls`, `grep`…): sólo para la suite, fuera del `PATH` |
| `/etc`, `/etc/portix/` | configuración común; la de Portix en su subdirectorio |
| `/var/lib/portix`, `/run/portix` | estado y sockets de los servicios de Portix |

`PATH` de bash: `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/portix/bin`. Como en
`/portix/bin` ya no hay nombres repetidos, el orden no puede confundir a nadie.

### 8. Escritorio

- Un icono **Terminal** (bash). La terminal integrada pasa a consola de recuperación.
- Las apps nativas hablan el protocolo de `portix-wm`; las de Linux, Wayland. Ambas se componen en el
  **mismo** escritorio, con portapapeles, foco y lista de ventanas comunes.

### 9. Pruebas de armonía (nuevas en la suite)

1. Tuberías cruzadas: un nativo de `/portix/bin` con `grep` de GNU, en los dos sentidos.
2. Un nativo hace `execve` de `/usr/bin/true` y bash ejecuta un nativo; códigos de salida correctos.
3. `kill -TERM` de bash a un nativo y al revés; `SIGCHLD` y `wait` cruzados.
4. Ficheros: lo que escribe uno lo lee el otro con los mismos permisos, fechas y bloqueos.
5. Frontera: un ELF Linux con `int 0x80` y un nativo con `syscall` reciben `ENOSYS` y dejan aviso; con `abi=watch` pasan y se cuentan.
6. Desde bash funcionan `instalar`, `persistencia`, `dmesg` y `depuracion`.
7. Escritorio: una ventana nativa y una Wayland a la vez, con foco y portapapeles entre ellas.
8. Ningún nombre de `/portix/bin` existe también en `/usr/bin` (la build falla si aparece uno).

### 10. Qué garantiza este modelo y qué no

Ningún diseño garantiza cero fallos. Este garantiza que **cada fallo tiene un sitio y una prueba**.

| Riesgo | Consecuencia | Mitigación y prueba |
|---|---|---|
| Un nativo compilado sin la nota ELF | Se trata como Linux y su primera `int 0x80` falla | La pone el `linker.ld` común y `portix-cc`; la build rechaza nativos sin nota |
| Software que hoy cruza la frontera sin saberlo | Deja de funcionar en `strict` | Modo `watch` primero, con contador; `strict` sólo con la suite limpia |
| Diferencias de semántica en el núcleo común | Un fichero o permiso se comporta distinto según quién lo use | Regla 5.1 y pruebas cruzadas (sección 9) |
| Rutas fijas a `/bin/...` en núcleo, escritorio y suite | Programas que no arrancan tras la migración | Inventario antes de migrar; la suite y el arranque en CI fallan si falta alguno |
| Un paquete de Debian nuevo trae un nombre que ya existe en `/portix/bin` | Vuelve a haber dos programas con el mismo nombre | Prueba 8 en la build; `pkg` avisa al instalar |
| Mantener dos ABI añade código y comprobaciones | Más tamaño y alguna instrucción más por syscall | Regla 6.1-2 (un byte, una comparación) y 6.1-3; el banco de pruebas lo mide en cada versión |
| Una optimización rompe la compatibilidad | Más rápido pero incorrecto | Ninguna optimización entra sin la suite completa en verde |

### 11. Alternativas consideradas

| Modelo | Ejemplos | Por qué no |
|---|---|---|
| Sólo ABI Linux | Asterinas | Lo más simple y algo menos de código, pero Portix deja de tener software propio |
| Linux en contenedor o máquina virtual | WSL2, Starnix (Fuchsia) | Ficheros y escritorio necesitan puentes; una VM entera gasta mucha más memoria: va contra el objetivo de consumo mínimo |
| Mezcla por syscall | Portix hoy | Sin frontera |
| **Personalidad por proceso y núcleo común** | WSL1, Linuxulator de FreeBSD | **Elegido**: convivencia real con frontera comprobable |

Lección de WSL1: sus problemas vinieron sobre todo de las diferencias de semántica entre Windows y
Linux en el núcleo compartido. Portix parte con ventaja porque su núcleo común ya es de semántica
Linux; la regla 5.1 obliga a mantenerlo así.

### 12. Código del núcleo

`kernel/src/syscall/linux/` (traducción de Linux), `kernel/src/syscall/portix/` (ABI nativa) y un
núcleo común con la lógica real. Así se trocea de paso `syscall/mod.rs` (~16 000 líneas).

### 13. Etapas

> **Superada por el plan maestro (T-052).** Esta tabla es el calendario original por versiones. El
> vigente son las etapas A–F del [plan maestro](../PLAN_MAESTRO.md#3-etapas). La personalidad por
> proceso se adelantó a la etapa A en modo `watch` (RFC-0005). Pasar a `strict` por defecto se
> decidirá más adelante con datos; ya no va en la v2.5.0.

| Etapa | Contenido |
|---|---|
| v2.1.1 | Seguridad y pendientes (autotest AHCI, `setfsuid`, `ls /dev` con `/dev/sda`, `cp` desde FAT, red en VirtualBox, escritorio simple y real). |
| v2.2.0 | Sin nada falso (programas y dispositivos de demostración, comprobaciones de la suite que no comprueban), CI con caché y 6 trozos, **banco de pruebas con línea base** antes de optimizar, estabilidad y DOOM real como primera función nueva. |
| v2.3.0 | Parte A (una terminal, órdenes de la integrada como programas, sin nombres repetidos, errores legibles) y parte B (personalidad por proceso, nota ELF, frontera en `watch`, árbol `/portix`, *merged /usr*, migración de rutas). |
| v2.4.0 | Perfiles `servidor`/`desarrollo` en sus tres capas, vDSO, núcleo sin tick en reposo, ISO con menos RAM, umbrales de regresión en la CI. |
| v2.5.0 | Pruebas de armonía, frontera `strict` por defecto, suite en los dos perfiles. |
| Después | División de `syscall/` por la frontera, imagen de servidor mínima, hardware real. |

El detalle y su estado se mantienen en [`ROADMAP.md`](../PLAN_MAESTRO.md#3-etapas).

## Revisión (2026-12-07)

- §5.1 «una sola representación interna, **con la semántica de Linux**» puede chocar con
  RFC-0002/0008 (objetos propios, Linux como capa). Propuesta: «representación interna propia;
  la semántica de Linux se garantiza en la frontera».
- §6.1-3 «la ABI nativa tiene que ganarse el sitio»: lo concreta la RFC-0009.

## Preguntas para el usuario

Ninguna abierta (§6, la ABI nativa, se decide en RFC-0009).

## Decisiones

- **2026-12-07 · §5.1 cambia** de «una sola representación interna, con la semántica de Linux» a
  **«una sola representación interna con semántica propia; la semántica de Linux se garantiza en
  la frontera»**. La capa de Linux traduce y es la que responde de que los programas vean
  exactamente lo que esperan; por dentro mandan los objetos y reglas de RFC-0008. El texto absorbido
  de `MODELO_DOS_ABIS.md` (T-052) se copia ya con este cambio.
- **2026-12-07 · `setuid` y `setgid` de Linux en la etapa A (T-152).** La capa de Linux no traduce
  las llamadas 105 y 106 (devuelven `ENOSYS`), un hueco que apareció al escribir la prueba de T-056.
  Van en la etapa A, sin esperar a T-119.

## Criterio de aceptación

Se cumple cuando sus tickets (T-058, T-118, T-119, T-120, T-121, T-152) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; absorbe íntegro `MODELO_DOS_ABIS.md` con §5.1 revisada (T-052) |

| `3a02bf5` (+`a5e2250`) | T-152 hecho: `setuid`/`setgid` (Linux 105/106) con semántica de Linux, ejercitados desde `/bin/abi-linux` (TEST 5038, sondas 5038/5039; la sonda baja primero el gid: tras el uid ya no hay CAP_SETGID); certificado 3335/3335/0 en la run 52423197424 |
Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
