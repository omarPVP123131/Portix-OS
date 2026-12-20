# T-248 · La Terminal de `portix-wm`, también en la imagen sin base

RFC-0015 (escritorio único). Informe del usuario del 2026-12-16
([`hallazgo.md`](../informe-iso/hallazgo.md) §5) y capturas de VirtualBox del 2026-12-20.

## Antes

**En la imagen completa (con bash y nano) ya funcionaba.** Son capturas en QEMU de `62edfd9`.

- La ayuda de DOOM dice `pkg deb-add chocolate-doom freedoom && pkg deb-add libegl1 libgles2
  libopengl0`, sin `run` ([captura](completa-doom-ayuda.png)).
- La Terminal es bash en un pty (T-111 L2). Una orden no congela el escritorio.
- Una orden de 95 caracteres llega entera ([captura](completa-linea-larga.png)).

**En la imagen sin base no.** `build.py --sin-base` es la imagen sin bash ni nano.

- `Sesiones::abrir_terminal` lanzaba siempre `/bin/bash -i`. Sin bash, `execve` fallaba y la
  Terminal quedaba en «bash no esta abierto: pulsa Intro». Intro volvía a fallar.
- El Editor de texto lanzaba `/usr/bin/nano`, que tampoco existe.
- La Ayuda seguía diciendo «Terminal: GNU bash en una ventana» y «Editor de texto abre nano».
- Lo único que había, la `/bin/sh` de Portix, no estaba hecha para un pty. Hace el eco y la edición
  de la línea ella misma, y el pty de `portix-wm` está en modo canónico con `ECHO`. En la captura de
  `sh` dentro de la Terminal de la imagen completa, cada orden salía dos veces: la escribía el pty y
  la volvía a escribir `sh` al recibir la línea. Además, el `—` de su saludo salía como `?`, porque
  la fuente es ASCII.
- La captura de VirtualBox del usuario es de una imagen anterior, con otra Terminal («Terminal POSIX
  (/bin/sh)»). Allí el aviso mandaba escribir `run pkg deb-add bash nano`, que en `/bin/sh` da
  `pkg: command not found` porque `run` es una orden de la consola del núcleo.

## Cambio

- **`portix-wm`.**
  - Sin bash, la Terminal abre `/bin/sh` y escribe en ella, y en la serie (`[WM-PTY] aviso: …`):
    «Esta imagen no trae bash: esta es la /bin/sh de Portix. Para bash y nano (con red): pkg deb-add
    bash nano». La orden es `sesion::INSTALL_BASE`; `pkg` es `/bin/pkg`, que está en el `PATH` de
    esa `sh`.
  - Sin nano, el Editor no lanza nada y dice «nano no esta instalado. En la Terminal, con red: pkg
    deb-add bash nano».
  - La Ayuda cambia esas dos líneas.
  - Cuando bash ya está, todo sigue igual que antes. Tras instalarlo, `exit` e Intro abren bash.
  - Las piezas nuevas viven en `sesion.rs` (`terminal_program`, `nano_path`, `help_line`,
    `announce_without_bash`). `main.rs` baja de 2136 a 2127 líneas y su deuda de tamaño no crece.
- **`/bin/sh`.**
  - `line_termios.rs` es nuevo. Mientras lee una línea en primer plano, el shell pone la terminal sin
    `ICANON` ni `ECHO` (como readline) y le devuelve su estado antes de cada orden.
  - Desde segundo plano no la toca. `TCSETS` no detiene a un `sh &` y dejaría la terminal cambiada.
  - En la consola del núcleo sin sesión del terminal del escritorio, la disciplina no mira el termios,
    así que allí no cambia nada.
  - El saludo pasa a «Portix OS - Ring-3 Shell».
- **La imagen sin base solo la construye la CI** (decisión del usuario, 2026-12-20). Lo hace el job
  «Imagen sin base (--sin-base)» de `build.yml`, en cada push, PR, tag y nocturna. Sin él en verde no
  hay release. El job hace tres cosas:
  1. Construye la completa y después la sin base, en el mismo job.
  2. Comprueba con `scripts/comparar_sin_base.py` que son iguales byte a byte salvo el sistema base.
     Todo lo que va antes de la raíz ext2 (arranque, FAT32, núcleo) tiene que ser idéntico. La raíz de
     la sin base, con `paquetes_base.inyectar` aplicado en el anfitrión, tiene que tener los mismos
     ficheros, enlaces, modos y bytes que la de la completa.
  3. Arranca la sin base con `scripts/sonda_sin_base.py` (con `ci_sonda_sin_base.sh`), que mide cinco
     cosas:
     1. La Terminal abre `sh` y avisa.
     2. Una orden sale una sola vez.
     3. Una línea de 300 caracteres llega entera y sale dos veces (la orden y su salida).
     4. `pkg deb-add bash nano` funciona tal cual en esa Terminal.
     5. Tras `exit` e Intro, abre bash.

## Prueba en local

En local no se construye la imagen sin base.

- **`sh` dentro de la Terminal de la imagen completa.** Es el mismo pty y el mismo termios que tendrá
  la Terminal sin base. Después del cambio, cada orden sale una vez, una línea de 270 caracteres llega
  entera y el saludo se lee bien ([captura](sh-en-pty-despues.png)).
- **`comparar_sin_base.py` con dos builds completas seguidas.** Los 38 797 312 bytes anteriores a la
  raíz son iguales y las 641 entradas de la raíz coinciden. Las builds son reproducibles, que es lo
  que necesita la comparación de la CI.
- **La suite.** Las secciones con `sh` interactivo (T-022 líneas largas, control de trabajos,
  SIGTTIN/SIGTTOU) se pasaron con `--solo`; el resultado está en el CHANGELOG.

## Resultado

Run [50654515525](https://github.com/omarPVP123131/Portix-OS/actions/runs/50654515525) (`b28fd8f`), todo al primer intento:

- **Byte a byte:** la sin base es la completa menos el sistema base; 38 797 312 bytes iguales antes de
  la raíz y 641 entradas, ninguna distinta.
- **Sonda:** medición 1, la Terminal abre `sh`, lista, con el aviso; 2, `echo T248 una vez` sale una
  vez; 3, la línea de 300 caracteres aparece 2 veces (orden y salida); 4, `pkg deb-add bash nano`
  instala bash y nano desde la Terminal; 5, tras `exit` e Intro la Terminal abre bash. Las capturas
  están en el artefacto del job.
- **Suite completa:** 3293/3293/0.

T-248 queda hecho. Queda un detalle menor fuera del ticket: la ayuda de `pkg` lista `update` dos veces.
