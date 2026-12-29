# Escritorio de Portix: simple y real

> **Estado:** vigente · **Depende de:** [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md) · **Revisado:** `c60afd4`

Plan aprobado para la v2.1.1 e implementado en el núcleo (`kernel/src/ui/window/`); sustituyó al escritorio de la v2.1.0. **Desde T-112 (2026-12-19) ese escritorio ya no existe:** el núcleo solo tiene la consola de texto y el escritorio es `portix-wm`, que abre `init` al arrancar (Ctrl+Alt+F1 escritorio, Ctrl+Alt+F2 consola; [`UI.md`](UI.md)). Las reglas de la sección 1 siguen valiendo para `portix-wm`; las secciones 2 a 4 describen lo que tenía el escritorio del núcleo y quedan como registro. Las reglas de la sección 1 están registradas en [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md), que manda si algo difiere.

El diseño vigente de `portix-wm` (menú, iconos y ventanas) está en [`UI.md`](UI.md); se pulió en T-297 (2026-12-29: pictogramas, botones a la derecha y fondo limpio), con la galería real en [`docs/evidencias/t297/`](evidencias/t297/).

El usuario probó la v2.1.0 en VirtualBox y lo resumió así: «el escritorio y la terminal en general son muy confusos». La decisión fue rehacerlo **más simple y con todo real**. Lo que hoy es decorado se retira y queda apuntado aquí, para volver cuando se pueda cumplir de verdad.

## 1. Reglas

1. **Todo lo que se ve es real.** Una cifra, un estado o un botón del escritorio sale del sistema en ese momento. Si un dato no se puede medir, no se muestra: tampoco una cifra «de ejemplo».
2. **Un nombre claro por cosa.** Nada de siglas como etiqueta (DM, VK, P2P, SYN, CP): el icono dice lo que abre.
3. **Una sola terminal.** «Terminal» abre GNU bash. La terminal integrada del núcleo pasa a llamarse **Consola de recuperación** y sólo se abre desde el menú, porque sirve cuando la raíz falla.
4. **Nada se abre solo**, salvo la Ayuda en el primer arranque.
5. **Sin jerga en pantalla.** Los tickets, la ABI, ENOSYS o «Ring 3» van a la documentación, no al escritorio.

## 2. Diseño

| Zona | Contenido |
|---|---|
| Barra superior | Botón **Portix** (menú), hora del RTC, estado de red real («Red: 10.0.2.15», «Sin red» o «Sin tarjeta de red») y distribución de teclado |
| Iconos | **Terminal** (bash), **Archivos**, **Editor**, **Calculadora**, **Monitor**, **Ayuda** |
| Barra inferior | El botón del menú y sólo las ventanas abiertas |
| Menú Portix | Los seis de arriba, **Consola de recuperación**, Reiniciar y Apagar |
| Monitor | CPU (núcleos reales y carga medida), memoria (total y libre reales), procesos (tabla real) y red (tarjeta, IP, MAC y paquetes reales) |
| Ayuda | Guía de una pantalla: abrir la terminal, instalar programas, dónde están los ficheros, cómo instalar Portix en un disco y dónde informar de un fallo |

## 3. Lo que se retira (para cuando se pueda cumplir)

| Elemento de la v2.1.0 | Qué era en realidad | Qué haría falta para volver |
|---|---|---|
| Monitor: pestaña «Clúster SSI» | Cuatro nodos, 64 vCPU y 128 GB inventados | Un clúster de verdad: red entre nodos Portix y memoria distribuida |
| Monitor: «Procesos» | Seis procesos fijos (`portix-wm`, `telnetd`…) | Nada: se sustituye por la tabla real |
| Monitor: «RAM» | Siempre «64 MB» | Nada: se sustituye por el total real del mapa de memoria |
| Monitor: «Red» | IP, MAC y paquetes fijos, «1000 Mbps Full Duplex» | Nada: se sustituye por los datos de `nic` |
| Barra: `[MIC DUPLEX]`, `[REC WAV]`, `VOL 100%`, `EXP · NET` | Etiquetas sin función | Mezclador y captura de audio reales (HDA) con volumen que se pueda cambiar |
| Navegador | No hace HTTP: muestra ficheros del VFS y un JSON generado con «HTTP/1.1 200 OK» delante | Un navegador sobre la pila TCP/TLS real (la que ya usa `curl`), con HTML básico |
| Vulkan 3D | No hay GPU ni Vulkan: dibuja por CPU con rótulos de «Venus VirtIO» | Driver virtio-gpu con virgl/Venus y una aplicación de ejemplo |
| Tienda P2P | Lista fija de paquetes; no hay red P2P | Una tienda gráfica sobre `pkg` (repositorios reales); lo P2P, después |
| Sintetizador | Rótulos de «AV1 8K HDR10+» y «4000 nits» | Sintetizador sobre el driver HDA real, sin rótulos de vídeo |
| DOOM 3D | Demo de *raycasting*, no es DOOM (el programa `/bin/doom` se borró en la 2.2.0) | Portar DOOM de verdad (doomgeneric) como programa de usuario |
| Asistente | Jerga para desarrolladores (tickets, ABI, ENOSYS) | Lo sustituye la Ayuda; lo técnico va a `docs/` |
| Texto de fondo | «Kernel híbrido Rust no_std · Sin certificación LTS…» | Se quita |
| Terminal del escritorio como «Terminal POSIX (/bin/sh)» | No es un shell: es la consola del núcleo con órdenes propias | Se queda como Consola de recuperación (sección 1, regla 3) |
| Menú del botón derecho | Repetía el menú con entradas a ventanas falsas | Nada: el botón Portix es el único menú |
| Modo híbrido (mosaico/flotante) y escritorios virtuales 1-4 | Botones que cambiaban un indicador; las ventanas no se reorganizaban | Un gestor de mosaico de verdad y escritorios con su propia lista de ventanas |
| Atajos F1-F12 | Abrían ventanas por número, varias de ellas falsas | Atajos configurables con nombre (p. ej. Super+T para la terminal) |
| Teclado | Se muestra «Teclado: US» fijo: el núcleo sólo tiene la distribución estadounidense | Hecho en T-229: distribuciones `es` y `latam` con teclas muertas, elegidas desde la barra y recordadas al reiniciar |
| `ps`, `free` y `mem` de la consola | Tabla de procesos y cifras de memoria fijas | Nada: leen el planificador y el asignador de marcos |

## 4. Pruebas

- `ui/window/verification.rs` recorre el escritorio con clics y teclas sintéticos, ya con el diseño nuevo: 15 pasos con nombre en `PASOS_UI` (seis ventanas e iconos, menú, Calculadora, las 4 pestañas del Monitor, Archivos, Editor, ventanas, Apagar, Consola de recuperación, redirección, tubería y `mount`).
- Las comprobaciones de la suite que dependen de lo retirado se sustituyen por otras sobre lo real: el Monitor muestra el PID 1 y la tarjeta de red activa, y el reloj coincide con el RTC.
- Hecho en la v2.1.1: `test_ui` (órdenes de la consola aparte) comprueba menú, iconos, Calculadora, pestañas del Monitor, Archivos, Editor, arrastrar, redimensionar, minimizar, cerrar y la confirmación de apagado, y compara el estado de red con la tarjeta y la tabla de procesos con el planificador. Las cinco comprobaciones del runner que hablaban de volumen, tienda, navegador y la terminal vieja se sustituyen 1 por 1, así que el total sigue en 3860. En la 2.2.0 (limpieza, etapa 1b) se quitan las líneas de `test_ui` que no describían el escritorio (épicas, «Render 3D», «Audio Duplex»…) y las órdenes inventadas que comprobaban.
- Hecho en T-106 (2026-12-08): `run_interactive_verification` devuelve el primer paso que falla (`Err(n)`, 15 pasos con nombre en `PASOS_UI`) y `test_ui` sólo imprime la línea de cada parte si pasaron sus pasos; si algo falla, dice qué paso. Antes las doce líneas salían juntas tras un único `bool` y el runner lanzaba `test_ui` doce veces para sacar doce resultados de él. Ahora lo lanza una vez y lee cada línea de esa salida (el total no cambia). Sale la línea «escritorios virtuales 1-4», que no tenía paso: esos escritorios se retiraron (tabla de arriba). Entra la de Apagar (paso 11), que no tenía línea. `scripts/audit/banners.json` fija la guarda de cada línea que lee el runner.
- Desde T-112 (2026-12-19): `test_ui` y `verification.rs` se borraron con el escritorio del núcleo. `test_console` (`kernel/src/console/terminal/commands/console_test.rs`, 12 pasos con nombre en `CONSOLE_STEPS`) comprueba la consola de texto sobre la que está en la pantalla, y solo imprime la línea de un paso si pasó. Las ventanas de `portix-wm` se prueban en el anfitrión (`scripts/test_t111_windows_host.py`) y en la suite con el ratón y el teclado de QEMU.
- Prueba manual en QEMU y en VirtualBox: arrancar, abrir cada icono y comprobar que ningún texto es fijo.
