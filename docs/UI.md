# Portix OS — Interfaz de usuario

> **Estado:** vigente · **Depende de:** [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md) · **Revisado:** `c60afd4`

Desde T-112 (2026-12-19) el núcleo **no tiene ventanas ni iconos**. La pantalla tiene dos dueños posibles:

- **La consola de texto del núcleo**, a pantalla completa, como una VT de Linux. Muestra los mensajes del arranque y queda detrás del escritorio.
- **`portix-wm`**, el escritorio. Es un programa de Ring 3 que `init` abre al arrancar (`portix-wm --session`). Mientras está delante, la pantalla y el teclado son suyos.

**Ctrl+Alt+F1** pone el escritorio delante y **Ctrl+Alt+F2** la consola, como las VT de Linux. Ver «Cambiar entre el escritorio y la consola» más abajo.

Las reglas del escritorio están en [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md): todo lo que se ve es real, cada cosa tiene un nombre claro, hay una sola Terminal, nada se abre solo salvo la Ayuda del primer arranque, y no hay jerga.

## Consola de texto del núcleo

Una rejilla de celdas de 8×16 sobre todo el framebuffer (128×47 en 1024×768) y una barra de título arriba, que recuerda las teclas: `Portix OS - consola de texto    Ctrl+Alt+F1 escritorio    Ctrl+Alt+T bash    'ayuda' lista las ordenes`. Muestra:

- los mensajes del arranque;
- la consola del núcleo (`root@portix:…#`), con sus órdenes: `help`, `run`, `desktop`, `install`, `persistence`, `ps`, `free`…;
- la salida de los programas que se lanzan con `run`.

Se escribe con el teclado PS/2 o por el puerto serie. Las dos entradas van a la misma línea, y lo que imprime la consola sale por los dos sitios. Las líneas del núcleo llevan color: verde si algo salió bien, ámbar para los avisos, rojo para los errores y cian para la información. **Ctrl+Alt+T** abre GNU bash en primer plano sobre la consola; `exit` vuelve a ella. Las órdenes `edit` y `hexedit` abren el editor del núcleo a pantalla completa, y al cerrarlo la consola se repinta.

La consola interpreta la salida como xterm: colores SGR (16, 256 y 24 bits), cursor (`CSI fila;col H` y movimientos relativos), borrado (`CSI 2J`, `CSI K`), regiones de desplazamiento, pantalla alterna `?1049`, autoajuste y tabuladores. También responde a `CSI 6n` y a DA. No pinta cada byte que llega. Guarda lo que ya está en la pantalla y, cuando toca, pinta solo las celdas que cambiaron. Si la pantalla subió, mueve los píxeles en vez de repintarlos. Así un programa que imprime miles de líneas no se frena esperando a la pantalla.

**Paso a gráficos.** Cuando un programa mapea el framebuffer (`portix-wm`, DOOM, un cliente Wayland), la consola deja de pintar, aunque sigue apuntando lo que llega. Cuando el último programa gráfico suelta la pantalla o termina, la consola se repinta entera. En la serie se ve `[CONSOLE] pantalla en modo grafico (pid N)` y después `[CONSOLE] pantalla de vuelta en modo texto`.

## Cambiar entre el escritorio y la consola

`init` abre `portix-wm --session` al arrancar, y el núcleo apunta ese proceso como **la sesión de escritorio** (`[DESKTOP] sesion de escritorio pid=N al frente` en la serie).

- **Ctrl+Alt+F2** para la sesión con SIGSTOP y le quita el teclado. En cuanto deja de correr, la consola se repinta entera (`[DESKTOP] consola al frente; sesion pid=N parada`). Parada no gasta CPU.
- **Ctrl+Alt+F1** le devuelve la pantalla y el teclado y la reanuda con SIGCONT. `portix-wm` repinta todo al reanudarse. Si no hay sesión, la consola lo dice y sugiere `desktop`.
- **Si la sesión muere**, la consola queda delante e `init` la abre otra vez (`init: el escritorio termino de forma inesperada …`). Tras **3 fallos en un minuto** deja de intentarlo y avisa: `init: el escritorio fallo 3 veces en un minuto … Escribe 'desktop' para intentarlo otra vez.`
- **La orden `desktop`** en la consola pone la sesión delante, como Ctrl+Alt+F1. Si no hay sesión, se la pide a `init` (SIGUSR1), que la abre de nuevo y olvida los fallos.
- **Si sale bien** (F12 o «Salir» del menú), `init` no la reabre: la consola dice cómo volver con `desktop`.
- **Si otro programa mapea el framebuffer** (`run portix-wm`, DOOM o un cliente Wayland lanzados desde la consola), la sesión se para mientras ese programa tiene la pantalla. Ctrl+Alt+F1 la recupera cuando el otro programa termina. Los programas que abre el propio escritorio (sus hijos) pintan con él y no lo paran.
- **Sin raíz** (modo degradado) no hay `init` ni escritorio: solo la consola.

La serie siempre es de la consola, esté delante quien esté. Las teclas del PS/2 son de quien está delante.

`test_console` comprueba todo esto sobre la consola que está en la pantalla (12 pasos, ver [`ESCRITORIO.md`](ESCRITORIO.md), sección 4). El intérprete y el repintado también se prueban en el anfitrión: `scripts/test_t112_console_host.py` cubre los TEST 3181, 4021, 4023 y 4024.

## Escritorio (`portix-wm`)

Una barra de tareas abajo con el botón **PORTIX OS** y las ventanas abiertas. El menú de inicio tiene: **Terminal** (GNU bash en un pty), **Archivos**, **Editor de texto** (nano), **Portix-Store**, **Visor de texto**, **Calculadora**, **Monitor del Sistema**, **Consola de recuperación**, **Instalar en un disco** y **Ayuda**. Las ventanas se arrastran por el título y tienen cerrar, minimizar y maximizar. F5–F8 cambian de escritorio, F9 activa el mosaico, F11 pasa a la siguiente ventana y F12 sale. Uso de la Terminal y sus límites en [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md).

La **Ayuda** se abre sola solo en la sesión que lanza `init` (`portix-wm --session`), y solo mientras no exista `/var/lib/portix/help-seen`. Al cerrarla se crea ese fichero y no vuelve a abrirse sola. Desde el menú se puede abrir siempre.

## Código

| Fichero | Qué hace |
|---|---|
| `kernel/src/ui/vt.rs` | El intérprete VT (xterm), sin pantalla ni llamadas al sistema. Lo comparten la consola del núcleo y la Terminal de `portix-wm` (que lo incluye con `#[path]`) |
| `kernel/src/ui/vt_screen.rs` | Qué celdas hay que pintar (diferencias con lo pintado y subidas) y el paso entre gráficos y texto. Solo datos |
| `kernel/src/ui/terminal_r3.rs` | La consola a pantalla completa: el estado (`Vt` + `Screen`), el pintado en el framebuffer, los dueños gráficos (`hand_over_screen`/`release_screen`) y la sesión de Ctrl+Alt+T |
| `kernel/src/console/terminal/mod.rs` | La consola del núcleo: cada línea va a la serie, al anillo de `dmesg` y a la pantalla con su color; el prompt y el eco |
| `kernel/src/ui/desktop.rs` | La sesión de escritorio de `init`: Ctrl+Alt+F1/F2, la parada mientras otro programa tiene la pantalla y el final de la sesión |
| `kernel/src/console/terminal/commands/console_test.rs` | `test_console` y la orden `desktop` |
| `userland/bin/init/` | Abre la sesión, la vuelve a abrir si muere y se rinde tras 3 fallos en un minuto |
| `userland/bin/portix-wm/` | El escritorio |

El bucle principal (`main.rs`) lee el teclado PS/2 y la serie, y pinta lo pendiente de la consola cada `RENDER_INTERVAL`. Sin actividad duerme en `hlt` hasta la siguiente interrupción. Las teclas que llegan mientras un programa está en primer plano son de ese programa: al volver a la consola se descartan y no aparecen en su línea.

## Fuente

La consola de texto del núcleo usa un mapa de bits 8×16 ASCII (32-127): sus textos van
sin tildes ni eñes. `portix-wm` usa una fuente TrueType suavizada, con acentos y ñ
correctos (T-227).
