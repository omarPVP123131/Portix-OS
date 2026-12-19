# Portix OS — Interfaz de usuario

> **Estado:** vigente · **Depende de:** [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md) · **Revisado:** `00911ed`

Desde T-112 (parte 1, 2026-12-19) el núcleo **no tiene ventanas ni iconos**. La pantalla tiene dos dueños posibles:

- **La consola de texto del núcleo**, a pantalla completa, como una VT de Linux. Es lo que se ve al arrancar.
- **`portix-wm`**, el escritorio. Es un programa de Ring 3 que se lanza con `run portix-wm` (en la parte 2 de T-112 lo lanzará `init` al arrancar). Mientras corre, la pantalla es suya. Al salir, la consola vuelve a pintarse entera.

Las reglas del escritorio están en [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md): todo lo que se ve es real, cada cosa tiene un nombre claro, hay una sola Terminal, nada se abre solo salvo la Ayuda del primer arranque, y no hay jerga.

## Consola de texto del núcleo

Una rejilla de celdas de 8×16 sobre todo el framebuffer (128×47 en 1024×768) y una barra de título arriba. Muestra:

- los mensajes del arranque;
- la consola del núcleo (`root@portix:…#`), con sus órdenes: `help`, `run`, `install`, `persistencia`, `ps`, `free`…;
- la salida de los programas que se lanzan con `run`.

Se escribe con el teclado PS/2 o por el puerto serie. Las dos entradas van a la misma línea, y lo que imprime la consola sale por los dos sitios. Las líneas del núcleo llevan color: verde si algo salió bien, ámbar para los avisos, rojo para los errores y cian para la información. **Ctrl+Alt+T** abre GNU bash en primer plano sobre la consola; `exit` vuelve a ella. Las órdenes `edit` y `hexedit` abren el editor del núcleo a pantalla completa, y al cerrarlo la consola se repinta.

La consola interpreta la salida como xterm: colores SGR (16, 256 y 24 bits), cursor (`CSI fila;col H` y movimientos relativos), borrado (`CSI 2J`, `CSI K`), regiones de desplazamiento, pantalla alterna `?1049`, autoajuste y tabuladores. También responde a `CSI 6n` y a DA. No pinta cada byte que llega. Guarda lo que ya está en la pantalla y, cuando toca, pinta solo las celdas que cambiaron. Si la pantalla subió, mueve los píxeles en vez de repintarlos. Así un programa que imprime miles de líneas no se frena esperando a la pantalla.

**Paso a gráficos.** Cuando un programa mapea el framebuffer (`portix-wm`, DOOM, un cliente Wayland), la consola deja de pintar, aunque sigue apuntando lo que llega. Cuando el último programa gráfico suelta la pantalla o termina, la consola se repinta entera. En la serie se ve `[CONSOLA] pantalla en modo grafico (pid N)` y después `[CONSOLA] pantalla de vuelta en modo texto`.

`test_consola` comprueba todo esto sobre la consola que está en la pantalla (12 pasos, ver [`ESCRITORIO.md`](ESCRITORIO.md), sección 4). El intérprete y el repintado también se prueban en el anfitrión: `scripts/test_t112_consola_host.py` cubre los TEST 3181, 4021, 4023 y 4024.

## Escritorio (`portix-wm`)

Una barra de tareas abajo con el botón **PORTIX OS** y las ventanas abiertas. El menú de inicio tiene: **Terminal** (GNU bash en un pty), **Archivos**, **Editor de texto** (nano), **Portix-Store**, **Visor de texto**, **Calculadora**, **Monitor del Sistema**, **Consola de recuperación**, **Instalar en un disco** y **Ayuda**. Las ventanas se arrastran por el título y tienen cerrar, minimizar y maximizar. F5–F8 cambian de escritorio, F9 activa el mosaico, F11 pasa a la siguiente ventana y F12 sale. Uso de la Terminal y sus límites en [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md).

La **Ayuda** se abre sola solo en la sesión que lanza `init` (`portix-wm --sesion`), y solo mientras no exista `/var/lib/portix/ayuda-vista`. Al cerrarla se crea ese fichero y no vuelve a abrirse sola. Desde el menú se puede abrir siempre.

## Código

| Fichero | Qué hace |
|---|---|
| `kernel/src/ui/vt.rs` | El intérprete VT (xterm), sin pantalla ni llamadas al sistema. Lo comparten la consola del núcleo y la Terminal de `portix-wm` (que lo incluye con `#[path]`) |
| `kernel/src/ui/pantalla_vt.rs` | Qué celdas hay que pintar (diferencias con lo pintado y subidas) y el paso entre gráficos y texto. Solo datos |
| `kernel/src/ui/terminal_r3.rs` | La consola a pantalla completa: el estado (`Vt` + `Pantalla`), el pintado en el framebuffer, los dueños gráficos (`ceder_pantalla`/`soltar_pantalla`) y la sesión de Ctrl+Alt+T |
| `kernel/src/console/terminal/mod.rs` | La consola del núcleo: cada línea va a la serie, al anillo de `dmesg` y a la pantalla con su color; el prompt y el eco |
| `kernel/src/console/terminal/commands/consola.rs` | `test_consola` |
| `userland/bin/portix-wm/` | El escritorio |

El bucle principal (`main.rs`) lee el teclado PS/2 y la serie, y pinta lo pendiente de la consola cada `RENDER_INTERVAL`. Sin actividad duerme en `hlt` hasta la siguiente interrupción. Las teclas que llegan mientras un programa está en primer plano son de ese programa: al volver a la consola se descartan y no aparecen en su línea.

## Fuente

Mapa de bits 8×16 en la consola y 8×8 en `portix-wm`, ASCII 32-127. Por eso los textos van sin tildes ni eñes.
