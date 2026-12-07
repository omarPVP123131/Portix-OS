# T-006 — trabajo y evidencia

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

**Estado: EN CURSO.** Los hitos dirigidos de `wl_shm` + `xdg-shell`, composición en `portix-wm`, terminal/entrada, GTK4/Cairo, DRM/VBE y `modetest` oficial pasaron entre el 4 y el 5 de noviembre de 2026. El 6 de noviembre también pasó **`kmscube` Debian sin modificar con EGL/GBM y Mesa llvmpipe por software**, captura del cubo con el proceso vivo y salida 0 del líder. Esto **no cierra T-006**: es una ruta VBE emulada y acotada, sin vsync físico, aceleración GPU, atomic KMS, PRIME/dmabuf ni Virgl; no certifica compatibilidad general Wayland/GTK/DRM. No se ejecutaron la suite integral del sistema ni pruebas en hardware físico con este kernel. Para respetar el límite de workspace, parte de los logs T-006 no enlazados individualmente desde Markdown se conserva sin pérdida en el archivo xz y su manifiesto (`evidencias/t006/ARCHIVO-LOGS-2026-11-07.md`, evidencia retirada); los logs citados directamente siguen en su ruta.

## Hito observado: Debian `weston-simple-shm`

Se usó el cliente oficial Debian sin modificar, SHA-256 `381e550976bd0060e6d795bf82f35ca9625a15a3779401beb49ad218ed85b43c`, con bibliotecas Debian reales. La sonda `scripts/sonda_t006_wayland.py` devolvió **RC 0 en 76 s** sobre una copia privada de la imagen.

La serie completa está en `docs/evidencias/t006/wayland-v7-serial.log`; el resumen y código de salida, en `wayland-v7.log`. La cadena observada incluye:

1. `get_registry` y dos roundtrips reales; recepción de `wl_compositor`, `wl_shm`, `wl_seat` y `xdg_wm_base` por el cliente.
2. Cuatro `wl_registry.bind`, eventos `wl_shm.format` y `wl_seat.capabilities`.
3. Creación de `wl_surface`, `xdg_surface` y `xdg_toplevel`; `configure(250,250)` y `ack_configure(101)` del cliente.
4. Recepción de un descriptor memfd por SCM_RIGHTS (`control=24`), `wl_shm_pool` de **250 000 bytes**, `wl_buffer` XRGB8888, attach, damage, frame y commit.
5. Lectura del contenido compartido y copia al framebuffer: `[T006-FRAME] ... 250x250 hash=3936111668 no_uniforme=true`.
6. `[T006-WINDOW] app_id=org.freedesktop.weston.simple-shm titulo=simple-shm framebuffer=250x250`, seguido de `wl_buffer.release` y callback de frame.
7. Salida normal del propio cliente: `simple-shm exiting`, `status=0`; el compositor terminó con código 0 y la consola siguió disponible.

El criterio no se basa en los antiguos mensajes EPIC/PASS ni en un registro simulado. El servidor de `userland/bin/portix-wl/src/real.rs` decodifica las peticiones recibidas, obtiene los IDs del cliente, mapea las páginas compartidas del memfd y exige un buffer no uniforme antes de contar el frame.

### Artefactos de la pasada

- Imagen `build/dist/portix.img`: `d96e3d5159485996d0421ac14c6a1bc8092577650335d617c0c7b9fa41a51540`.
- Kernel `build/kernel.bin`: `b3dafbde28beed7b8aaca99240ddc9cf6773c95fde3f53c31663146a76c56a9c`.
- `portix-wl`: `9073299dc49963880800c99066e6753b2a19e08f9cf0de74b70ebbb3c0a289d0`.
- Manifiesto completo de binarios, fuentes y registros: `docs/evidencias/t006/wayland-v7-sha256.txt`.

Las rutas bajo `build/` son artefactos generados y pueden no sobrevivir a una renovación del sandbox; los hashes y las evidencias textuales quedan en `docs/`.

## Hito observado: ventana wl_shm dentro de `portix-wm`

El servidor real se encapsuló para poder ejecutarse embebido en el WM. `portix-wm` conserva la propiedad del framebuffer, procesa Wayland con espera no bloqueante y crea una ventana externa que participa en el orden Z. El buffer actual no se libera mientras sigue usándose en repintados; sólo se envía `release` para el buffer anterior cuando otro lo sustituye. El modo aislado `--once` conserva su comportamiento.

La nueva ruta de la misma sonda, `scripts/sonda_t006_wayland.py --wm`, ejecutó `run portix-wm --wayland-client` y devolvió **RC 0 en 85 s**. Además de toda la negociación y el mismo frame `250x250 hash=3936111668 no_uniforme=true`, la serie contiene:

- `[T006-WM-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell`.
- `[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm`, emitido sólo después de que `composite_at` copió el buffer en la ventana durante el repintado del escritorio.
- `simple-shm exiting`, `[T006-CLIENT] ... status=0` y cierre limpio del WM con vuelta al prompt.

El control aislado se repitió sobre la misma imagen después de la refactorización (`wayland-v8.log`): **RC 0 en 79 s**. Evidencias WM: `wm-v1.log` y `wm-v1-serial.log`.

Artefactos de esta pasada:

- Imagen: `a0ee9d7173ab6254e53ca33170fa3d6d3f0b34ab4dde6e353c351c0a656338b9`.
- Kernel: `af2200e1ec04959b37d2847c4f0d92401663a5970f3dd89aa6e58dd37b450677`.
- `portix-wm`: `1ebe54ce16aa83bd584f5622e7dc012dcd8acc3cd7f1f2c130ff1716305e1498`.
- `portix-wl`: `7338cc5f22e6796bc349b49d8b27b833a5d0f1d4a888229afbbb2b5885d1cbc8`.
- Manifiesto: `docs/evidencias/t006/wm-v1-sha256.txt`.

## Hito observado: Debian `weston-terminal` y salida del shell PTY

Se preparó `weston-terminal` desde el mismo paquete oficial Debian 14.0.2-1, sin modificar el ELF: SHA-256 `2a17b4f5f75892187156e9a9cccafd9d495cc6e3dfe7acb52bff9c5289b13e9b`. La sonda instala su cierre de bibliotecas mediante `pkg deb-add` y descarga únicamente el terminal y los tres PNG de decoración que el toolkit exige; no instala el compositor Weston ni sus componentes DRM/EGL.

La pasada reforzada `terminal-v10` devolvió **RC 0 en 176 s** y comprobó:

1. Negociación real de compositor, shm, seat y xdg-shell; pools memfd y `SCM_RIGHTS`; regiones `wl_region.add/destroy`; configure/ack y ARGB8888.
2. Primer frame `311x315`, formato 0, hash `518783006`, no uniforme, con título `Wayland Terminal` y `app_id=org.freedesktop.weston.wayland-terminal`.
3. Segundo frame `311x315`, hash `4224132681`, después de que el hijo PTY completara `login_tty` y ejecutara el shell. La sonda exige ese segundo frame, ausencia de syscalls Linux sin traducir, ausencia de fallo del compositor y cliente interactivo todavía vivo; no exige falsamente que una terminal persistente termine con status 0.
4. `docs/evidencias/t006/terminal-v10.png`, captura QMP real: muestra la ventana Weston, el texto `Portix OS - Ring-3 Shell v3.5 (100% Rust)` y el prompt del shell. Es evidencia de arranque y salida PTY, **no** de entrada de teclado ni de ejecución de comandos.

Las regresiones sobre la misma imagen quedaron verdes: `wm-v2` con `weston-simple-shm` dentro del WM, **RC 0 en 87 s**, y `wayland-v9` standalone, **RC 0 en 88 s**. El primer frame XRGB conservó hash `3936111668` y el cliente terminó con status 0.

Artefactos de esta pasada:

- Imagen: `afda30f09c412fd055d683de0561c8689841af8a0e6e7618372990851dc3ae6b`.
- Kernel: `c02d79db0121868fb674f4be8c9eea76b7ede2a232aabecc812daa8e782ae9d8`.
- `portix-wm`: `fd668ee1d837bbcf2233824b5ccf3253b80b93bba738af31d4a1fbabba694351`.
- `portix-wl`: `055c7e00eddc0fc1cc34ba0ee5a9e0bde72617959f1f123b1a69c3b84423a44b`.
- Manifiesto verificado de imagen, binarios, cliente, recursos, fuentes y evidencias: `docs/evidencias/t006/terminal-v10-sha256.txt`.

## Hito observado: `wl_keyboard`, foco y comandos reales

La pasada `terminal-keyboard-v3` terminó **RC 0 en 181 s** sobre la imagen `build-keyboard-v2`. El servidor anuncia `WL_SEAT_CAPABILITY_KEYBOARD`, crea `wl_keyboard` y envía una keymap US XKB completamente expandida por memfd/`SCM_RIGHTS`. El recurso tiene 64 753 bytes sin includes (64 754 con el NUL del protocolo), SHA-256 `aac34a6e47f67dc9908bdc118df5aa0c57f39279419113a0fa7fc790616fccde`; fue validado además con `xkb_keymap_new_from_string` y `xkb_state_new` en el anfitrión.

El WM envía `enter`/`leave` de foco, `modifiers` y pares press/release con códigos evdev. La sonda escribió 55 caracteres por la UART, incluidos Enter y `>` con Shift:

```
echo t006-pty-ok
echo t006-pty-ok > /tmp/t006-keyboard
```

Se observaron las 55 secuencias `[T006-KEY]`, foco `enter=1` y después `enter=0`. `terminal-keyboard-v3.png` muestra la primera orden, su salida `t006-pty-ok` y la segunda orden. Tras Tab + `q`, el WM cerró, y el shell serie leyó `/tmp/t006-keyboard` con contenido exacto `t006-pty-ok`: esto prueba ejecución, no sólo eco de caracteres. El hijo Weston terminó mediante el SIGINT de `stop_child` (`status=2`); no se afirma cierre natural por el botón del cliente.

Regresiones sobre la misma imagen: standalone `wayland-v10`, **RC 0 en 91 s**, y `wm-v3`, **RC 0 en 98 s**. Ambas negociaron también la keymap; `simple-shm` terminó status 0 y conservó el primer hash XRGB `3936111668`.

Artefactos de esta pasada:

- Imagen: `1de6c3514d8745d7d3967bc54f48f1feb49eef31f2eec76bc3eb9e01d6177188`.
- Kernel: `2d72d237988b477bb6c9f09149ecfa0b3ba04ddd8731029ebc7c3f8c17ec2306`.
- `portix-wm`: `ff066d26184e22c250ccc966387b7e9638fcf6fb7b5ba6c92f9cb61ffece5a0b`.
- `portix-wl`: `4266b906b93e14390bfdc575d316adcfdae2a48d7bb8223f1368cb6b3794a728`.
- Manifiesto: `docs/evidencias/t006/terminal-keyboard-v3-sha256.txt`.

La inyección fue por UART, no por un teclado físico/USB; la distribución es US fija y sólo se validó Shift como modificador. Estos límites no se convierten en compatibilidad de entrada general.

## Hito observado: `wl_pointer` y cierre natural de `weston-terminal`

La pasada final `terminal-pointer-v9` terminó **RC 0** sobre una imagen completa recién construida, sin `--reuse` ni actualización del WM por HTTP. El servidor anuncia `WL_SEAT_CAPABILITY_POINTER | WL_SEAT_CAPABILITY_KEYBOARD`, crea `wl_pointer` y emite `enter`, `motion` y `button` con coordenadas locales. El hit-testing usa la región de entrada de la superficie xdg principal; los commits de la superficie simple de cursor se aceptan sin tratarlos como una ventana xdg. El WM sólo enruta el puntero cuando cambia la posición o el botón y no entrega ese clic simultáneamente a su decoración nativa.

La sonda mantuvo las 55 teclas, las dos órdenes y el archivo real, y añadió un clic HMP en la “X” oficial de Weston. La secuencia aceptada incluye:

```text
[T006-POINTER] enter=1 surface=10 x=260 y=47
[T006-BUTTON] state=1 ... secuencia=1
[T006-BUTTON] state=0 ... secuencia=2
[T006-DISCONNECT] cliente Wayland
[T006-INPUT] teclas_enviadas=55 botones_enviados=2
[T006-CLIENT] pid=60 status=0
```

El release activa el manejador de la decoración del propio cliente: `weston-terminal` destruye sus objetos, sale con status 0 y el socket se desconecta antes de la limpieza del WM. Después, Tab + `q` devuelve el foco y cierra el WM; el shell serie ejecuta `cat /tmp/t006-keyboard` y comprueba el contenido exacto `t006-pty-ok`. No se sustituyó este cierre por un SIGINT ni se relajó la condición de status 0. `terminal-pointer-v9.png` conserva la captura QMP con las órdenes y su salida; también se guardó `terminal-pointer-v9-after-click.png`.

Las regresiones finales se ejecutaron sobre **la misma imagen**, cuyo SHA-256 se verificó idéntico antes y después de las tres pasadas:

- `wm-v5`: **RC 0**, `simple-shm` embebido, primer frame XRGB `3936111668` y status 0.
- `wayland-v13`: **RC 0**, standalone, negociación/configure/create_buffer visibles y status 0.
- `terminal-pointer-v9`: **RC 0**, con todos los criterios de teclado, puntero, desconexión, archivo y consola.

Artefactos de este conjunto:

- Imagen: `b9c621a48ffdb3e89d46d047b252317c8c5727486955c54da5f082ff70f8958d`.
- Kernel: `89cb1118f5809eb403e48d432fd763090f7b087018dc17e432064db2fd7d3675`.
- `portix-wm`: `21b99b968d1ef0fd737ae27960327ecdeaf80133847224ed39cb89f2ee233c91`.
- `portix-wl`: `fefb97f28d829cbb972bfa5f37473420386e86496b215bfca34f1ec42555399f`.
- Manifiesto verificado: `docs/evidencias/t006/terminal-pointer-v9-sha256.txt`; resultado de `sha256sum -c`: `terminal-pointer-v9-sha256-verificacion.log`.

### Fallos intermedios que delimitaron la corrección

Las pasadas `terminal-pointer-v1`–`v5` y los controles A/B no se contabilizan como éxitos. El contador del bucle demostró que el WM no estaba bloqueado: en los casos con cero teclas, el temporizador de inactividad de 8 s podía cerrar la sesión antes de que la sonda empezara UART. La excepción ahora mantiene viva únicamente una terminal Wayland conectada; `wm-v4` detectó que aplicarla también a `simple-shm` impedía su cierre CI, y el alcance se corrigió antes del conjunto final.

Después, las trazas reales `WAYLAND_DEBUG` mostraron que el release sí destruía la terminal, pero el WM podía quedar reintentando una respuesta sobre el socket que estaba cerrándose. `send_all` ahora reconoce `POLLHUP/POLLERR/POLLNVAL`, no espera indefinidamente y convierte `EPIPE` de esa carrera en desconexión natural; los contadores de teclado y botones sobreviven al cierre del objeto cliente. Una retirada accidental del `WAYLAND_DEBUG` standalone también hizo fallar las comprobaciones textuales de `wayland-v11`; se restauró sólo en ese lanzador, porque la sonda lo usa para verificar `ack_configure` y `create_buffer`.

## Hito observado: foco por clic entre ventana nativa y Weston

La opción nueva `scripts/sonda_t006_wayland.py --terminal --focus-click` valida la ruta de activación que ya existía en el WM; este hito no modificó el código del compositor ni del WM. La pasada `terminal-focus-v1` terminó **RC 0** y añadió estas condiciones sin retirar ninguna anterior:

1. Tras las 55 teclas iniciales, clic real HMP en la ventana nativa id=2, en `(700,150)`: llega `[T006-FOCUS] enter=0` para `wl_keyboard`.
2. Se envía `z` por UART con la ventana nativa activa. El segmento serie contiene **cero** eventos `[T006-KEY]` de Wayland; la captura muestra esa `z` en el prompt nativo.
3. Clic de retorno en una zona visible de Weston, `(450,400)`: llega un nuevo `[T006-FOCUS] enter=1` y se escribe `echo t006-focus-ok > /tmp/t006-focus`.
4. La secuencia total llega a **92 teclas**; después del cierre natural, el shell serie verifica tanto `/tmp/t006-keyboard` como `/tmp/t006-focus` con contenidos exactos.

El resultado final conserva press/release, desconexión natural y status 0: `[T006-INPUT] teclas_enviadas=92 botones_enviados=4`. Los cuatro botones corresponden a los clics de foco y al press/release de cierre. `terminal-focus-v1-focus.png` muestra simultáneamente la `z` nativa y la orden de foco ejecutada en Weston.

Sin reconstruir entre las pasadas, las regresiones `wayland-v14` y `wm-v6` también terminaron **RC 0**, con `simple-shm` status 0. El SHA-256 de la imagen permaneció idéntico antes y después de esas regresiones.

Artefactos:

- Imagen: `c1eb8b466b81c90c33ad0581bb3e22c6d22c0afac49ff595723c2a76e2a0c9bc`.
- Kernel: `360356d2420adafbd4a0cec6b27173fb8f63e686393ebd6418d3fad7e9beec7a`.
- `portix-wm`: `21b99b968d1ef0fd737ae27960327ecdeaf80133847224ed39cb89f2ee233c91` (idéntico al hito anterior).
- `portix-wl`: `fefb97f28d829cbb972bfa5f37473420386e86496b215bfca34f1ec42555399f` (idéntico al hito anterior).
- Manifiesto verificado, 29 entradas: `docs/evidencias/t006/terminal-focus-v1-sha256.txt`.

## Hito observado: Ctrl+C por PS/2, Control XKB y VINTR del PTY

La opción `scripts/sonda_t006_wayland.py --terminal --ctrl-c`, composable con `--focus-click`, ejecuta `sleep 300` en el shell de Debian `weston-terminal`, envía Ctrl+C como tecla PS/2 mediante QMP `sendkey` y exige después la orden real `echo t006-ctrl-ok > /tmp/t006-ctrl`. El archivo se comprueba desde el shell serie sólo después del cierre natural del cliente; los contadores de entrada por sí solos no bastan.

La ruta aceptada atraviesa componentes reales y separados:

1. El decodificador PS/2 del kernel ya registraba Control, pero lo descartaba al traducir la letra. Ahora Ctrl+letra produce su código C0; para Ctrl+C, ETX.
2. `portix-wl` traduce ETX a evdev `KEY_C=46` con la máscara XKB `Control=4`, y envía modifiers antes del par press/release. Enter, Tab y Backspace conservan sus teclas especiales anteriores; la sonda exige expresamente `ascii=10 key=28 modificadores=0` para impedir la regresión observada en una versión intermedia.
3. El cliente oficial, sin modificar, aplica XKB y escribe ETX en el maestro PTY. La ruta de escritura del maestro ahora consume VINTR con la disciplina predeterminada y envía SIGINT al `fg_pgid` registrado por `TIOCSCTTY/TIOCSPGRP`, en vez de copiarlo como un byte ordinario a la tubería del esclavo.
4. El `sleep` termina, el shell recupera el prompt y ejecuta la orden posterior. Después se conservan los press/release del puntero, la desconexión, el status 0 y la vuelta a la consola.

La pasada `terminal-ctrl-v3` terminó **RC 0**. Su serie crudo contiene, en orden:

```text
[T006-KEY] ascii=3 key=46 modificadores=4 secuencia=66
[PTY] VINTR -> SIGINT grupo=70 procesos=1
PROC: exit PID=70 name='/bin/sleep' ...
[T006-INPUT] teclas_enviadas=101 botones_enviados=2
[T006-CLIENT] pid=60 status=0
```

El shell serie leyó `t006-ctrl-ok` desde `/tmp/t006-ctrl`. `terminal-ctrl-v3-ctrl.png` muestra además el prompt recuperado y la orden posterior dentro de la ventana Weston oficial.

La combinación `--terminal --focus-click --ctrl-c` también pasó: `terminal-focus-v2` terminó **RC 0** con **138 teclas**, **cuatro botones**, foco nativo/Wayland, VINTR y los tres archivos (`keyboard`, `focus` y `ctrl`) verificados. Sin reconstruir, `wayland-v15` y `wm-v7` terminaron **RC 0** con `simple-shm` status 0. El SHA-256 de la imagen base permaneció idéntico durante el conjunto.

### Fallos intermedios conservados

- `terminal-ctrl-v1` no es una pasada válida: el ETX enviado por UART fue interceptado por la TTY serie, que envió SIGINT al grupo de `portix-wm` y lo terminó. Además, el primer mapeo genérico capturaba Enter como otro Ctrl+letra. Se cambió la inyección de Ctrl+C a PS/2 y se conservaron las teclas de control especiales; no se relajó ninguna aserción.
- `terminal-ctrl-v2` ya entregó `ascii=3 key=46 modificadores=4` sin matar al WM, pero `sleep 300` siguió vivo y `/tmp/t006-ctrl` no existió. Esa pasada acotó el defecto al PTY, cuya escritura carecía de VINTR; tampoco se contabiliza como éxito.

Artefactos del conjunto verde:

- Imagen: `3df7e1f52437742961544475ae770c108c45f23f6d902c9505a55a37a6d05a21`.
- Kernel: `facdfa94b38583350a5297ef3b6f7521683d50f6fd4b5c247673a5b79313ac0c`.
- `portix-wm`: `794ec70d2d701bd7fe7669fdbc3dc9fecacfae52629798c64305efb6d15470ad`.
- `portix-wl`: `b8e49aeb50a78d51b82d78b37dbba17b6cc698ba032f524696bebbd66b788895`.
- Manifiesto verificado, 36 entradas: `docs/evidencias/t006/terminal-ctrl-v3-sha256.txt`; comprobación: `terminal-ctrl-v3-sha256-verificacion.log`.

El alcance es deliberadamente estrecho: se probó Ctrl+C con la configuración termios predeterminada y PS/2 emulado por QMP, no una disciplina termios completa, otros atajos, layouts adicionales ni hardware/USB físico.

## Correcciones que condujeron a los hitos

- Despacho Linux 46/47 (`sendmsg`/`recvmsg`) y `poll` de listeners AF_UNIX basado en conexiones pendientes reales.
- Páginas memfd realmente compartidas entre mappings y procesos, con herencia de `fork`; Linux 319 (`memfd_create`).
- `recvmsg(..., MSG_DONTWAIT)` propaga el carácter no bloqueante a esa operación sin alterar permanentemente `O_NONBLOCK`. libwayland necesita recibir `EAGAIN` en la lectura que sigue a los datos ya obtenidos para poder despacharlos.
- Linux 285 (`fallocate`) llega a la implementación nativa; Weston lo invoca mediante `posix_fallocate` al crear el pool.
- Linux 232/233 adaptan `epoll_wait`/`epoll_ctl` al `epoll_event` Linux empaquetado de 12 bytes sin cambiar la ABI nativa de 16 bytes; Linux 283/286/287 conectan `timerfd_create/settime/gettime` con el subsistema existente.
- `wl_compositor.create_region`, ciclo de vida de `wl_region`, unión/sustracción de rectángulos y referencias opaca/de entrada de `wl_surface`. El render acepta XRGB8888 y ARGB8888 premultiplicado, mezcla alfa sobre el destino y honra la región opaca.
- Linux 112 (`setsid`) y `TIOCSCTTY`: el proceso conserva su PTY de control a través de `fork`/`exec`, lo desvincula en `setsid`, y cada PTY registra sesión y grupo en primer plano; `TIOCGPGRP/TIOCSPGRP` usan ese estado para descriptores PTY. Esto permitió que `forkpty/login_tty` llegara al shell real.
- `wl_seat.get_keyboard`, keymap XKB por memfd/`SCM_RIGHTS`, foco `enter`/`leave`, `modifiers` y teclas evdev. El evento `keymap(uint,fd,uint)` ocupa 16 bytes: el fd viaja sólo en ancillary; una versión inicial con 12 bytes fue rechazada por libwayland como `message too short` y se corrigió sin insertar un fd ficticio en el cuerpo. El WM da foco exclusivo a la ventana Wayland al aparecer y Tab permite devolverlo al escritorio.
- Ctrl+letra en el decodificador PS/2 produce los códigos C0; `portix-wl` emite la letra evdev con la máscara XKB correspondiente sin reapropiarse de Enter/Tab/Backspace. En el maestro PTY, VINTR predeterminado se consume y señaliza al grupo en primer plano mediante el subsistema de señales ya existente.
- `wl_seat.get_pointer`, eventos `enter`/`leave`/`motion`/`button`, coordenadas surface-local, hit-testing con la región de entrada y tolerancia del ciclo attach/commit de la superficie de cursor. El envío no bloqueante detecta HUP/errores al cerrar y conserva los contadores tras desconectar; la excepción de inactividad se limita a la terminal interactiva para no alterar el cierre CI de `simple-shm`.

Controles dirigidos asociados:

- `unix-v4.log`: intercambio AF_UNIX 24/124 bytes, `poll`, control ancillary y segunda lectura `MSG_DONTWAIT` con `rc=-1, errno=11` en ambos extremos; **RC 0, 16 s**.
- `shm-v4.log`: memfd preparado una rama con `posix_fallocate` y otra con `ftruncate`, compartición entre procesos, herencia y 16 remaps; **RC 0, 16 s**.
- Los controles son pruebas acotadas, no suites completas ni certificación del sistema.

## Hito observado: GTK4 Widget Factory oficial y `mremap` (5 de noviembre)

`gtk4-widget-factory` procede del paquete oficial Debian trixie `gtk-4-examples 4.18.6+ds-2`, sin modificar el ELF. El paquete conserva SHA-256 `f488adb7a59e489951068cb969b593ec721f2a48e8bdef2941163edd3b166a2e` y el ejecutable `d51e5277f591cf3f5d903e3fc613d6192d9ed335aecea895e91f1bffe1daa62e`. La sonda instala el cierre Debian real, compila los esquemas GSettings con el `/usr/bin/glib-compile-schemas` instalado y comprueba su salida 0; no usa un cliente reescrito ni píxeles sintéticos.

La pasada final `gtk4-v22-final` partió de una imagen recién compilada e instaló todo en una copia privada. Terminó **RC 0** y observó:

1. `GskCairoRenderer`, conexión Wayland, `app_id=gtk4-widget-factory`, título `GTK Widget Factory` y un primer buffer ARGB8888 de **1138×786** no uniforme, compuesto dentro de `portix-wm` tras **41,895 s** desde su lanzamiento.
2. Ctrl+D por PS/2 con `KEY_D=32` y XKB Control. El commit posterior exigido por la sonda fue `frame=21 hash=1695356337 hash_anterior=3347854127 no_uniforme=true`; `gtk4-v22-final-dark.png` muestra el tema oscuro real.
3. Ctrl+Q con `KEY_Q=16`, desconexión natural de Wayland, dos teclas y ningún botón, salida del proceso oficial con **status 0** y vuelta al shell. No hubo #GP, cierre forzado, traza `STRACE` ni la variable temporal `MALLOC_MMAP_THRESHOLD_`.

### Causa de memoria y controles A/B

El #GP inicial en `gtk_css_selector_tree_match` no se corrigió ocultando el síntoma. Dos defectos de `sys_mremap` quedaron reproducidos por `scripts/sondas/t006_mremap.c`, un fixture estático sin libc que usa syscalls directos:

- La expansión comprobaba el hueco adyacente sólo con `translate()` y podía crecer sobre una VMA perezosa sin marco. El control anterior terminó con código 4; ahora la PTE cruda también cuenta como ocupada.
- Tras una expansión in-place no se avanzaba `proc.mmap_base`; el siguiente `mmap(0)` podía devolver `old+old_size` y sustituir la primera página añadida. Después de corregir sólo el primer defecto, GTK4 seguía fallando y el segundo control terminó con código 12. El high-water queda por encima del rango ampliado.

Con ambos arreglos, el mismo fixture exige reubicación cuando hay vecina, preservación de payload, páginas nuevas a cero, independencia de las VMA y no solape del siguiente `mmap`. `mremap-v21-despues` y `mremap-v22-final` terminaron **RC 0**. GTK4 volvió a pasar en v21 sin el A/B de malloc y en v22 con los diagnósticos temporales retirados. La sonda y el fixture permanecen en `scripts/sonda_t006_mremap.py` y `scripts/sondas/t006_mremap.c`.

### Regresiones sobre la imagen GTK4 final

Desde la misma imagen preservada `build/dist/t006-gtk4-final.img` (SHA-256 `3183ea585b27b2c89cb1d6506ff161b693b5fe986f17fa3a891978f4bec8cf1e`):

- `wayland-v22-final2`: `weston-simple-shm` standalone negoció y compuso el primer XRGB con hash histórico **3936111668**, y salió con status 0, **RC 0**. La ejecución `wayland-v22-final` anterior no se contabiliza: el paquete ya estaba instalado y el arnés esperó incorrectamente `instalados:` ante `[DEB-OK] nada que instalar`; se corrigió sólo esa aceptación del arnés.
- `terminal-v22-final`: `weston-terminal` completó **138 teclas**, **cuatro botones**, pérdida/recuperación de foco por clic, Ctrl+C/VINTR y tres archivos verificados desde el shell serie. La decoración oficial cerró por `wl_pointer` con desconexión natural y status 0, **RC 0**.

La build limpia final terminó en **167,0 s**. Huellas principales: BIOS `a6e645a414d5718fe369a88cb644d09cda4315facd78d302f9086c9ecb1be2a3`, kernel `35220851b92258e6449e698c657d4715cea48e78b26bdfbe71f9cd2b1b36b33b`, `portix-wm` `070abe9cf1f854b0d6f0d14cfd5dea859311f01dd2dfb084d19d34285acd7cb2` y `portix-wl` `71115cca4f3d143cb1608168bc4c42e4f49725298422a42da23e7ac4f258c918`. Registros, PNG y manifiesto: `docs/evidencias/t006/gtk4-v22-final*`, `mremap-v22-final*`, `wayland-v22-final2*`, `terminal-v22-final*` y `gtk4-v22-final-sha256.txt`.

Alcance: GTK4 se validó mediante **wl_shm + Cairo**, no mediante GPU. No se ejecutó la suite integral; estas pasadas no certifican otros programas GTK, todos los atajos, varios clientes simultáneos ni Wayland general.

## Hito observado: `/dev/dri/card0`, dumb buffers y scanout VBE (5 de noviembre)

Se añadió `kernel/src/drivers/gpu/drm_device.rs`, un backend acotado llamado **`portix-vbe`** que utiliza el modo real publicado por el framebuffer de firmware. No reutiliza los conectores 1080p/4K ni la VRAM ficticia del módulo DRM estático anterior. En QEMU el modo observado es **1024×768, 24 bpp**: los objetos de usuario son XRGB8888 y `SETCRTC` convierte cada píxel a BGR24 durante el blit al LFB.

El nodo y la UAPI dirigida comprenden:

- `/dev/dri/card0`, el directorio `/dev/dri`, `VERSION`, `GET_CAP` y discovery de un CRTC, conector y encoder mediante `GETRESOURCES`, `GETCONNECTOR`, `GETENCODER` y `GETCRTC`.
- `CREATE_DUMB`, `MAP_DUMB`, dos `mmap` compartidos del mismo objeto, `ADDFB`, `GETFB` y `SETCRTC`; limpieza con `RMFB`, `DESTROY_DUMB`, `GEM_CLOSE` y `munmap`.
- Marcos físicos reales con una referencia del objeto y otra por cada mapping. Destruir el handle no invalida los mappings ya creados; el último `munmap` devuelve los marcos. Un guard deshace PTE y referencias si la creación del mapping falla a mitad.

`scripts/sondas/t006_drm.c` es estático, sin libc ni libdrm, y sus requests/tamaños se comprobaron contra `drm.h`/`drm_mode.h` del anfitrión. `scripts/sonda_t006_drm.py` no acepta el simple mensaje del kernel: captura el LFB mediante QMP y decodifica el PNG sin sustituir píxeles.

El control anterior `drm-v23-antes` falló al abrir el nodo. Las primeras pasadas nuevas también se conservan como fallos: la ruta ya existía, pero el dispositivo rechazó el modo porque el LFB era de 24 bpp. La pasada final `drm-v23-final` terminó **RC 0**, con estos resultados:

1. Version/capabilities y discovery correctos; controles `EINVAL`/`ENOENT` para capacidad, bpp, handle, offset y mapping privado inválidos.
2. Dos mappings distintos comparten los cuatro colores escritos en el BO. Un objeto pequeño se cierra por GEM y su handle desaparece.
3. `SETCRTC` produce una captura **1024×768** con rojo `(255,0,0)`, verde `(0,255,0)`, azul `(0,0,255)` y blanco `(255,255,255)` en los centros exactos de los cuatro cuadrantes.
4. Tras `RMFB` y `DESTROY_DUMB`, los mappings conservan los datos; el doble destroy devuelve `ENOENT`, ambos `munmap` pasan y el proceso sale con código 0. Los marcos libres vuelven a **109744**, el valor anterior a la prueba.

Regresiones sobre la misma build: `mremap-drm-v23` **RC 0** (`lazy_neighbor`, high-water, payload e independencia) y `wayland-drm-v23` **RC 0** con el `weston-simple-shm` oficial, hash de frame `3936111668` y status 0. Anfitrión: **296 pruebas OK, 4 omitidas**, sin hallazgos en la auditoría rápida.

Build final en **42,3 s**. Kernel SHA-256 `679a1e08aa69ef907cb3bd5336eba29d73d8f9a86e58a0576616416dcdcceeda`; imagen `2bd395cec279bbfab1f26b6ddf37617210e76c59bfc43d4e63d3ff123409fa01`; fixture `990b4f12f8d293f6977106f8a3a02af6647a015e965a400e730d731bab6b9651`. Evidencia y manifiesto: `docs/evidencias/t006/drm-v23-final*`, `drm-v23-antes*`, `mremap-drm-v23*`, `wayland-drm-v23*` y `drm-v23-final-sha256.txt`.

Alcance de aquel corte v23: era **dumb KMS con shadow copy sobre VBE**, no aceleración GPU. Aún no se habían demostrado llvmpipe/GBM/EGL ni page-flip/events, logrados después sólo en la ruta acotada v40; tampoco se validaron PRIME/dmabuf, planos universales, atomic, varios CRTC, Virgl, hardware físico ni suite integral.

## Hito observado: `modetest` oficial de libdrm (5 de noviembre)

Se extrajo sin modificar `/usr/bin/modetest` del paquete oficial Debian `libdrm-tests 2.4.124-2`; el ELF conserva SHA-256 `efee11b03e18ab2e1f66e8a398f2d140f559a46841063a15f2927e640dbba208`. `scripts/preparar_t006_drm_clients.sh` fija también el hash del paquete y `scripts/sonda_t006_modetest.py` vuelve a verificar el binario dentro del invitado antes de ejecutarlo.

La pasada `modetest-v27` ejecutó `run /usr/bin/modetest -M portix-vbe -c` y terminó **RC 0**, con salida del proceso **0** y discovery real:

```text
Connectors:
1  1  connected  Virtual-1  0x0  1  1
  #0 1024x768 60.00 ...
```

Para este backend sin busid se selecciona por nombre con `-M`. La orden inicial `-D /dev/dri/card0` hacía que esta ruta de libdrm buscara ese texto como busid; no se contó como evidencia ni se cambió el cliente para evitar el fallo.

La interoperabilidad oficial destapó dos diferencias que la sonda raw inicial no cubría:

1. `drmGetVersion` consulta primero las longitudes y en el segundo ioctl pasa exactamente `name_len`, `date_len` y `desc_len`; libdrm reserva el byte NUL adicional. El kernel reservaba otro byte y copiaba sólo `portix-vb`. `drm_cadena` ahora copia hasta la capacidad UAPI exacta, y la sonda raw reproduce el patrón de dos llamadas de libdrm.
2. `modetest` consulta también propiedades y planos. Se añadieron `OBJ_GETPROPERTIES` para los objetos CRTC/conector válidos y `GETPLANERESOURCES`: ambos devuelven listas vacías porque este backend legacy aún no expone propiedades ni planos universales. Los IDs de objeto inválidos devuelven `ENOENT`. Antes, el `EINVAL` del kernel dejaba recursos nulos y la limpieza del cliente terminaba en `#PF`.

La regresión `drm-v27` pasó **RC 0**, incluidos los nuevos controles de capacidad exacta/propiedades/planos y los cuatro píxeles QMP exactos. Sobre la misma imagen, `mremap-modetest-v27` pasó **RC 0** y `wayland-modetest-v27` compuso el `weston-simple-shm` oficial con hash `3936111668`, status 0 y **RC 0**. Anfitrión: **296 pruebas OK, 4 omitidas**, auditoría sin hallazgos y `git diff --check` limpio.

La compilación incremental del kernel terminó en **20,5 s**; se inyectó con su stage2 en una copia de la imagen que ya contenía los paquetes oficiales. Kernel SHA-256 `85801545dcb561c10ff8e81ee195aa05fc4e72f8fe674362ff56331f67118091`; fixture `2127551ec27a20ee599106e74ee0c8f92e9647b728bc898a1ae3f4ac4377a771`; imagen `build/dist/t006-modetest-v6.img` SHA-256 `8031b28dc7d5eddfedc64326a9ba4f351b597280479cba99325c27563c1eb922`. Evidencia final: `docs/evidencias/t006/modetest-v27*`, `drm-v27*`, `mremap-modetest-v27*`, `wayland-modetest-v27*` y `host-modetest-v27-final.log`; manifiesto de 46 entradas `modetest-v27-sha256.txt`, verificado **46/46 en aquel momento**. En v40 las rutas vivas habían cambiado: la reverificación actual obtuvo 34 coincidencias, 11 archivos modificados y una imagen de `build/` ausente; ver `modetest-v27-reverificacion-v40.log`. Se conserva intacto el manifiesto histórico, sin presentar sus 46 rutas como verificables hoy. No fue una build limpia integral ni una repetición de GTK4.

Este hito certifica únicamente discovery KMS con el cliente oficial y la regresión dumb VBE. `kmscube`, GBM/EGL, Mesa/llvmpipe, planes universales, atomic, PRIME/dmabuf, page-flip/events y Virgl siguen pendientes.

## `kmscube` oficial: ADDFB2 y corrección de pistas `mmap` (6 de noviembre)

El `kmscube` oficial Debian, sin modificar (SHA-256 `62fefff785138c95d54affbfeca03feb7eb9682e2ad98046d41e38c8473e15df`), se ejecuta con `-D /dev/dri/card0 --count=2`. El criterio exige salida 0, `Rendered 1 frames` y una captura QMP real con al menos 16 colores en una rejilla; desde v39 también exige capturar con el líder vivo, como se detalla más abajo.

- El `EINVAL` inicial de `ADDFB2` se acotó al formato XRGB8888 lineal de un plano. El kernel acepta el layout lineal y rechaza modificadores no admitidos; `drm-v29` y la regresión posterior `drm-v37` terminaron **RC 0**, con los cuatro píxeles QMP exactos y conservación de los mappings tras destruir el handle. No se afirma soporte general de modificadores.
- Las trazas `kmscube-v31` a `v36` localizaron el fallo de instrucción de llvmpipe después de `SETCRTC`. En v31 la misma página pasó de una PTE ejecutable a otra NX; v33–v35 identificaron peticiones reales `mprotect` de LLVM, no un escritor oculto de la PTE. LLVM mantiene bloques de código y datos de sólo lectura separados y les aplica RX y R, respectivamente ([fuente LLVM 19](https://raw.githubusercontent.com/llvm/llvm-project/release/19.x/llvm/lib/ExecutionEngine/SectionMemoryManager.cpp)).
- La secuencia decisiva `kmscube-v36-mmaphints-serial.log` muestra que dos `mmap` anónimos sin `MAP_FIXED` recibieron `0x300038226000`: una pista libre no avanzó `mmap_base` y el fallback de la siguiente pista ocupada reutilizó esa misma página. También se observó la reutilización de una pista por `mmap(0)`. El alias entre los bloques de LLVM hacía que la protección R de datos pusiera NX sobre código JIT. No se ignoró ninguna protección ni se modificó LLVM.
- `sys_mmap` eleva ahora el high-water a `max(base, pista + páginas)` cuando acepta una pista no fija; las pistas inferiores no lo hacen retroceder y `MAP_FIXED` no cambia la base por esta rama. Se retiraron las trazas JIT temporales. La sonda estática `t006_mremap` cubre pista ocupada, reserva perezosa, `mmap(0)`, pista baja y preservación de datos. En el control A/B sin la línea de corrección salió **18** por sustitución de la pista (`mremap-v37-control*`); con el kernel corregido salió **0** (`mremap-v37*`). La build completa v37 terminó **RC 0** en 118,9 s; las comprobaciones rápidas del anfitrión ejecutaron **296 pruebas, con resultado OK y 4 omisiones**; la auditoría no tuvo hallazgos (`check-repo-v37.log`).
- La pasada estricta `kmscube-v37` con el kernel corregido verificó el SHA del ELF, inicializó EGL 1.5/Mesa llvmpipe y llegó a `SETCRTC` sin repetir el #PF de instrucción de v36. Avanzó hasta `failed to queue page flip: Invalid argument`: el backend de v37 todavía no implementaba ese ioctl. El proceso no terminó con código 0, no apareció `Rendered 1 frames` y la captura QMP quedó gris uniforme. La sonda terminó **RC 4**, no es un frame aceptado. El código oficial usa después `select` y `drmHandleEvent`; esas rutas tampoco quedan validadas por esta pasada.
- Regresiones posteriores con el mismo kernel: `modetest-v37` verificó el ELF oficial y enumeró `Virtual-1`/`1024x768` con salida 0; `wayland-v37` compuso el frame real de `weston-simple-shm`, hash `3936111668`, y el cliente salió 0; `shm-v37` y `unix-v37` también pasaron. Todas las sondas dieron **RC 0**. Son controles dirigidos, no una nueva suite integral ni una repetición de GTK4.

Huellas v37: kernel `ed9e90b967cc39175a1d57f2fe9d75e02079cdd98706dd9463eb900ea32f68c1`; imagen BIOS base `3de2e757f2cbfa756ce96680cca7f4faa57ea51e2409693b1c519b8210a4fcc5`; invitado con paquetes `8c5eeb2d509b09fb1a9ee2332153b075fe37d4123d049acb466df66f69e14b58`. Debido a la renovación del entorno se reconstruyó la imagen y se instalaron los paquetes en una copia nueva; las imágenes temporales v2/v4 anteriores no sobrevivieron. Los logs y capturas de v27–v37 permanecen en `docs/evidencias/t006/`.

## Hito dirigido: `kmscube` oficial, presentación software y espera (6 de noviembre)

El cliente Debian íntegro `/usr/bin/kmscube`, SHA-256 `62fefff785138c95d54affbfeca03feb7eb9682e2ad98046d41e38c8473e15df`, ejecutó `-D /dev/dri/card0 --count=2` sobre copias privadas de la imagen v40. El ELF se comprobó **también dentro del invitado**; no se modificó el cliente ni se sustituyeron sus píxeles. El cliente inicializó EGL 1.5, GBM y el renderizador **llvmpipe (LLVM 19.1.7, 128 bits)**. Los mensajes `MESA-LOADER: failed to retrieve device information` y `Modifiers failed!` aparecieron, pero no impidieron la ruta lineal observada.

En la pasada final `evidencias/t006/kmscube-v40d-vivo.log` (evidencia retirada) y su serie (`evidencias/t006/kmscube-v40d-vivo-serial.log`, evidencia retirada):

1. La sonda [`sonda_t006_kmscube_cr.py`](../../scripts/sonda_t006_kmscube_cr.py) envió **un solo CR** y esperó a `[DRM] PAGE_FLIP copia software completada`. Ese marcador se emite sólo después de copiar un BO real al framebuffer VBE.
2. QMP respondió a `stop` y a `query-status` con `paused`; la serie drenada aún no contenía `exit` para el **PID líder 3** ni retorno a consola. Se capturó entonces `evidencias/t006/kmscube-v40d-vivo.png` (evidencia retirada): 1024×768, 686 colores en la rejilla y un cubo coloreado claramente visible. Su SHA-256 es `e531b84a4ec8da0c2ec22143e49b70b7bb37880b85e91430a536fc152fd3d553`. Las pasadas independientes v40b y v40c también dieron RC 0 y la misma captura.
3. Tras `cont`, el cliente informó `Rendered 1 frames`, no `user interrupted!`; el líder salió **code=0** y volvió la consola. El runner terminó **RC 0**. Aunque se solicitó `--count=2`, se cita literalmente lo que informó el cliente, sin convertirlo en una medición de rendimiento o de refresco.
4. Durante `exit_group` un hilo llvmpipe aún activo recibió SIGKILL y terminó con **137**; no se presenta ese valor como salida del líder ni se afirma que todos los hilos salieran 0. Los registros contienen ambos resultados.

### Qué se implementó y qué cubren las sondas

- El `PAGE_FLIP` legacy acepta el caso normal y la bandera de evento; valida CRTC, FB y flags y copia de inmediato el XRGB8888 lineal del BO al LFB BGR24. Cuando se solicita, genera un evento DRM de 32 bytes **después** de la copia. Es una cola acotada de **128 eventos por descripción abierta**; sus duplicados y descendientes comparten la descripción y los eventos, mientras aperturas independientes tienen sus propias colas.
- `read`, `poll`, `select` y `pselect` observan la cola; se añadieron gestión de `O_NONBLOCK`, `FD_CLOEXEC`, `dup`/fork/exec y limpieza de referencias. La sonda `evidencias/t006/drmflip-v40.log` (evidencia retirada) terminó RC 0 y comprobó bloqueo y despertar, FIFO/capacidad, conservación ante `EFAULT`, fork con cierre del padre, exec con CLOEXEC/herencia, `EMFILE` y salida 0 del líder. La captura QMP (`evidencias/t006/drmflip-v40.png`, evidencia retirada) verificó amarillo `(255,255,0)`, cian `(0,255,255)`, magenta `(255,0,255)` y negro `(0,0,0)` en el segundo BO. No certifica en general ausencia de fugas.
- `select` Linux 23 y `pselect6` Linux 270 se traducen a la implementación nativa, basada en `poll`; se comprueban conjuntos, timeout, `EBADF`/`EFAULT`/`EINVAL`, pipes, EOF y despertar. La sonda `evidencias/t006/select-v40.log` (evidencia retirada) pasó con salida 0, incluyendo stdin real, señal, handler, `EINTR` y restauración de máscara; los timeouts nativos cero también se probaron. Como control negativo, `evidencias/t006/select-v37-control.log` (evidencia retirada) detectó `ENOSYS` y salió 2 con el kernel anterior. La prueba de señales configura la máscara base mediante la ABI **nativa**: no demuestra todavía interoperabilidad completa con las demás syscalls de máscaras Linux ni la atomicidad POSIX frente a carreras.
- Las regresiones sobre copias del mismo invitado v40 pasaron con **RC 0**: `mremap` (`evidencias/t006/mremap-v40.log`, evidencia retirada) y pistas `mmap`, `drm` (`evidencias/t006/drm-v40.log`, evidencia retirada) con RGB/blanco QMP exactos (`evidencias/t006/drm-v40.png`, evidencia retirada), `memfd` (`evidencias/t006/shm-v40.log`, evidencia retirada), `AF_UNIX` (`evidencias/t006/unix-v40.log`, evidencia retirada), `weston-simple-shm` (`evidencias/t006/wayland-v40.log`, evidencia retirada) con frame no uniforme/hash `3936111668` y status 0, y `modetest` (`evidencias/t006/modetest-v40.log`, evidencia retirada) oficial, `Virtual-1`/`1024x768` y status 0. No son una nueva prueba de GTK4 ni la suite integral.

**Límites de implementación:** la copia VBE es síncrona y el evento significa que la copia software acabó, **no** que se haya observado vblank físico ni que la imagen esté libre de tearing. Secuencia y timestamp son software, no una medición del refresco. La ruta ensayada es legacy, lineal de un plano y con un solo CRTC/conector; no prueba atomic KMS, PRIME/dmabuf, modificadores generales, múltiples CRTC, Virgl, aceleración GPU, aislamiento completo de recursos DRM entre procesos ni compatibilidad DRM general. Los fd sets se limitan a 1024 bits y el proceso tiene actualmente `MAX_FDS=32`; el reloj de espera tiene granularidad del PIT. Las reservas dumb también son acotadas. No se ejecutaron pruebas físicas ni una suite QEMU integral con v40.

### Controles de evidencia y conservación

- La sonda histórica [`sonda_t006_kmscube.py`](../../scripts/sonda_t006_kmscube.py) envía CRLF y toma la foto **después** de la salida; se conserva por historia, pero **no es segura para aceptar nuevas pasadas**. El CR despacha la orden y el LF restante queda como entrada real: el cliente oficial imprime `user interrupted!`. El control de stdin (`evidencias/t006/stdin-v38-control.log`, evidencia retirada) compara ambos casos. No se suprimió la entrada legítima ni se alteró `kmscube`.
- `evidencias/t006/kmscube-v38-cr.png` (evidencia retirada) y su log original se preservan como **evidencia invalidada**: la captura posterior al cierre muestra el escritorio, no el cubo, aunque tenga 77 colores y el log histórico haya impreso PASS. Una imagen no uniforme, por sí sola, no identifica qué proceso la produjo. Ver `evidencias/t006/kmscube-v38-cr-invalidado.txt` (evidencia retirada). La sonda nueva exige la ventana temporal de proceso vivo, borra una captura anterior antes de pedir otra y comprueba QMP/exit; once pruebas unitarias incluyen un cierre anterior al `stop` y el fallo de conservación con RC 6. Los tests QMP simulados no sustituyen QEMU real.
- La primera instalación/render v40 llegó a imagen viva y líder 0, pero al intentar `--preserve` falló la copia por **ENOSPC**; el runner de entonces devolvió erróneamente RC 0. Se recuperó mediante `rename` la copia privada ya detenida y se comprobó su SHA antes y después de recuperar bloques vacíos (registro (`evidencias/t006/recuperar-imagen-v40.log`, evidencia retirada)). No se oculta ese fallo: la aceptación se repitió sobre dicha imagen en v40b/v40c/v40d. El runner corregido devuelve **RC 6** si falla la conservación solicitada, y v40d comprobó además una **conservación real exitosa** (registro (`evidencias/t006/preservacion-v40d.log`, evidencia retirada)).
- La build completa reutilizó artefactos de compilación, terminó **RC 0 en 56,7 s** (log (`evidencias/t006/build-v39-completa.log`, evidencia retirada)); no se presenta como build limpia. Kernel `f97aa9e3950d5025f4b55639434e837f6f0d6bbaa075cfa9c78a1b3ef283b113`; BIOS base `7b798ec391848c307ea810d85893a09f6ee640f812b9087dfaf330be3c67470a`; imagen con paquetes v40 `9fae2236e82a27d594a61a7a0e3b7a74fbc7ca2b3be9b75155097b486c90b1a4`. Se leyó el kernel desde la propia imagen y coincidió con el binario compilado (procedencia (`evidencias/t006/procedencia-v40.log`, evidencia retirada)); el hash de la imagen fuente permaneció estable en las regresiones.
- La ABI inventariada incluye **158 traducciones Linux**; ocho pruebas del inventario pasaron. Las comprobaciones rápidas finales del anfitrión dieron **307 casos: 303 aprobados y 4 omitidos**, auditoría sin hallazgos y enlaces correctos. Incluyen controles negativos que imprimen `[FAIL]` de forma esperada; el resultado de `unittest` y del checker es OK. No reemplazan la compilación ni la suite integral.
- El manifiesto v37 se revalidó sin cambios (resultado (`evidencias/t006/kmscube-v37-reverificacion-v40.log`, evidencia retirada)). El manifiesto histórico v27 se mantiene intacto —SHA-256 `5df1dee8c8804eb46383187ec62ece9e18bc263f8aa539d8f3710ec09091a03e`—; su **46/46 es histórico**, no verificable hoy en las mismas rutas: 34 OK, 11 archivos modificados y una imagen ausente (reverificación (`evidencias/t006/modetest-v27-reverificacion-v40.log`, evidencia retirada)).

El nuevo manifiesto v40 (`evidencias/t006/t006-v40-evidencias-sha256.txt`, evidencia retirada) cubre logs, capturas y una instantánea parcial (`evidencias/t006/t006-v40-snapshot.tar.gz`, evidencia retirada) de las fuentes y binarios relevantes. La lista interna de hashes permite cotejar ese contenido al extraerlo; no es un snapshot completo del repositorio. **Los discos/imágenes bajo `build/` son transitorios y no se guardan en los snapshots del workspace**; la captura, registros, manifiestos y archivo parcial sí quedan en `docs/evidencias/t006/`. La preservación v40d se observó en la sesión, pero no garantiza que esa imagen generada sobreviva a un reinicio del entorno.

Para repetir con una imagen ya preparada y aún disponible, desde la raíz:

```sh
python3 -u scripts/sonda_t006_kmscube_cr.py \
  --img build/dist/t006-kmscube-v40.img --reuse \
  --serial docs/evidencias/t006/kmscube-repro-serial.log \
  --capture docs/evidencias/t006/kmscube-repro.png
```

Tras perder `build/`, hay que reconstruir la imagen y volver a preparar/instalar los paquetes fijados; por ejemplo `bash scripts/preparar_t006_drm_clients.sh`, `python3 scripts/build.py --no-run --no-vm --no-iso` y después la misma sonda contra `build/dist/portix.img` **sin `--reuse`**. Con `--preserve` debe elegirse un destino nuevo dentro de `build/dist/` y disponer de espacio suficiente. La reconstrucción depende de las herramientas y paquetes externos y no promete un hash idéntico.

## Señales Linux, sockets y regresiones con la build completa (6 de noviembre, v41–v45)

**Estado: T-006 sigue EN CURSO.** Se corrigieron defectos concretos detectados al volver a ejecutar programas Linux reales, sin presentar estos casos como compatibilidad POSIX/Linux general.

### Controles negativos y correcciones

- **Máscaras y espera de señales:** en el control v40 (`evidencias/t006/sigmask-v40-control.log`, evidencia retirada) cuatro ejecuciones separadas del ELF de prueba fallaron con códigos 41–44: tamaño de `rt_sigprocmask`, representación de bits Linux, argumentos/valor de `rt_sigpending` y `rt_sigtimedwait` 128 ausente. Las rutas Linux 14, 127, 128 y la máscara de `pselect6` 270 ahora traducen sus argumentos y representación; `rt_sigpending` nativo también consulta las pendientes en vez de escribir cero. La prueba del anfitrión confirmó que Linux acepta tamaños de 0 a 8 bytes para `rt_sigpending` y copia exactamente esa cantidad. El caso dirigido v45 pasó tamaño, punteros, máscaras, pendientes, `EAGAIN`, envío, espera y restauración (registro y líder 0 (`evidencias/t006/sigmask-v45.log`, evidencia retirada)).
- **Bit 64 y `fork` de glibc:** el control v41 (`evidencias/t006/sigmask64-v41-control.log`, evidencia retirada) rechazó la máscara que incluye la señal Linux 64. En el control de fork (`evidencias/t006/forkmask-v41-traza-mask-serial.log`, evidencia retirada) glibc intentó una máscara completa, recibió `-EINVAL` y el padre y el hijo acabaron con máscara `1` en vez de `0xa00` (líder 53). Se conservan los 64 bits mediante conversión de representación: el bit interno 0, que no representa una señal nativa, almacena como sombra el bit Linux 64. Las sondas actuales comparan máscara en padre e hijo tanto con ese bit apagado como encendido y prueban alias/restauración de `pselect`; v45 pasó (`evidencias/t006/forkmask-v45.log`, evidencia retirada). **Conservar un bit de máscara no implementa la entrega de la señal 64:** la prueba separada exige que esa entrega no se atribuya al sistema y que `rt_sigtimedwait` la rechace. En el control v42 (`evidencias/t006/badsig-v42-control.log`, evidencia retirada), señal 65 devolvía el errno equivocado; ahora `kill` propaga `EINVAL`, comprobado junto con `tkill`/`tgkill` en v45.
- **EOF falso en socket:** `memfd` falló dos veces en v41 después de pasar en v40. La traza (`evidencias/t006/shm-v41-traza.log`, evidencia retirada) observó `SIGCHLD` bloqueada y pendiente, un escritor aún vivo y `read=0`; no era prueba de que el otro extremo hubiese cerrado. Sondas independientes en el anfitrión y en Portix reprodujeron el EOF falso en v40/v41 ante señal bloqueada (`evidencias/t006/socksig-v41-control.log`, evidencia retirada), y en v41 ante señal capturada (`evidencias/t006/sockeintr-v41-control.log`, evidencia retirada) o ignorada (`evidencias/t006/sockign-v41-control.log`, evidencia retirada). La lectura de `SocketPairEnd` ahora espera datos/cierre o señal entregable no ignorada, devuelve `EINTR` cuando corresponde y conserva `EAGAIN` en no bloqueante; no se usa un timeout artificial como EOF. Las tres sondas v45 (`evidencias/t006/pruebas-nucleo-v45-resumen.log`, evidencia retirada) pasaron con cierres reales, igual que memfd entre procesos independientes, herencia `fork` y 16 remaps. Las sondas de handlers en Portix usan la disposición **nativa**, no demuestran `rt_sigaction` Linux.
- **Espera con señal ajena al conjunto:** el control v43 (`evidencias/t006/sigwaitign-v43-control.log`, evidencia retirada) produjo `EINTR` falso para una señal ignorada (líder 61), mientras el anfitrión esperó y recibió la señal del conjunto. El filtrado de interrupciones de `rt_sigtimedwait` excluye señales ignoradas y las propias del conjunto esperado; la sonda de v45 recibió `SIGUSR1` sin `EINTR` y otra comprobó que una señal **capturada fuera del conjunto** sí causa `EINTR` y ejecuta el handler. El límite actual de espera es **10 segundos**.

### Resultados y procedencia

- **v43:** tras el A/B, pasaron máscaras, las tres clases de señal en sockets, fork, select, memfd, DRM flip, mremap, DRM y AF_UNIX; también Weston, modetest, kmscube y GTK4. Los controles de bit 64 apagado/encendido se ampliaron y pasaron en v43b. La prueba de señal ignorada en `sigtimedwait` encontró después el defecto v43 descrito arriba.
- **v44 incremental:** pasó el mismo conjunto y las dos pruebas nuevas de espera de señales (núcleo (`evidencias/t006/pruebas-nucleo-v44-resumen.log`, evidencia retirada), gráficos/clientes (`evidencias/t006/regresiones-v44-resumen.log`, evidencia retirada)). El primer intento de `select` **no llegó a ejecutar el fixture**: no se detectó el disco ATA y el sistema quedó sin PID 1 (serie (`evidencias/t006/select-v44-serial.log`, evidencia retirada)); el reintento (`evidencias/t006/select-v44-reintento.log`, evidencia retirada) pasó. Antes, `shm-v42` también había fallado al arrancar init. Para no confundir el arranque con la semántica de la prueba, se alternaron ocho arranques del control v41 reconstruido y ocho de v44: **8/8 y 8/8** alcanzaron PID 1 y los hashes de ambas fuentes permanecieron intactos (registro (`evidencias/t006/arranque-ab-v44.log`, evidencia retirada), seriales individuales en `arranque-ab-v44/`). La muestra no reproduce ni explica la intermitencia y no la descarta.
- La build completa (`evidencias/t006/build-v44-completa.log`, evidencia retirada) terminó **RC 0 en 50,1 s**, reutilizando artefactos: no fue una build limpia. Su kernel `ef1574d410ba12451d676a22f7898a3c107d9926a856e2b1c9c2d12cc046fc5b` es **distinto** del incremental v44 `5e0eb0202c2fbe64edc38a2b0bc7e042d99abb97a45795765d82b421ac548eb7`. La comparación (`evidencias/t006/kernel-hello-diagnostico-v45.log`, evidencia retirada) encontró en el primero el `hello.elf` embebido de 256 bytes generado al comenzar la build, y en el segundo el ELF de userland de 17 576 bytes generado después; no demuestra que sea la única diferencia ni reproducibilidad. Ambos binarios de kernel y esos ELF se conservan en `docs/evidencias/t006/`.
- **v45 prueba exactamente el kernel de la build completa:** se inyectaron su kernel y stage2 en copias de las imágenes ya preparadas v44, y se verificó el SHA del kernel extraído desde LBA 68 en ambas (procedencia (`evidencias/t006/procedencia-v45.log`, evidencia retirada)). La imagen Debian fue `94f835025de7203e7bc2ddab01ca7f149a3412ff690cdcf3bbd0d96c062580b3` y la GTK4 `7aadf6f43a0275316d53feaa083029a9fa6aa921dcc4d9ec056b9f6709379382`; sus hashes permanecieron estables tras las sondas. **Esto no es una instalación desde cero:** se reutilizó el rootfs con paquetes de la imagen v43/v44.
- En QEMU/BIOS, **17 sondas v45 devolvieron RC 0**: `sigwaitign`, `sigwaiteintr`, `sigmask`, `socksig`, `sockeintr`, `sockign`, `forkmask`, `select`, `shm`, `drmflip`, `mremap`, `drm`, `unix`, Weston `simple-shm`, `modetest`, `kmscube` y GTK4 (núcleo (`evidencias/t006/pruebas-nucleo-v45-resumen.log`, evidencia retirada), gráficos/clientes (`evidencias/t006/regresiones-v45-resumen.log`, evidencia retirada); cada una tiene log y serie propios). Weston produjo frame no uniforme 250×250 y status 0; `modetest` descubrió `Virtual-1` a 1024×768. En kmscube (`evidencias/t006/kmscube-v45.log`, evidencia retirada), QMP capturó el cubo (`evidencias/t006/kmscube-v45.png`, evidencia retirada) con VM pausada y PID 3 vivo, 686 colores; luego el líder salió 0 y un worker 137 durante `exit_group`. GTK4 compuso su primer frame en 42,344 s, Ctrl+D cambió el frame (`evidencias/t006/gtk4-v45-dark.png`, evidencia retirada) y Ctrl+Q cerró con status 0 (registro (`evidencias/t006/gtk4-v45.log`, evidencia retirada)). Los clientes son los ELF Debian oficiales, sin modificación; se reutilizaron sus instalaciones ya preparadas donde el runner lo permite.
- Comprobaciones del anfitrión: **307 casos, 303 OK y 4 omitidos**, auditoría de `test_posix` sin hallazgos y enlaces correctos; 19 pruebas ABI/runner pasaron. Una primera invocación de unittest usó un nombre de módulo incorrecto y falló por `ImportError`; se conserva por separado y se repitió con el nombre correcto. Inventario ABI generado: **159 traducciones Linux**, sin implicar compatibilidad completa. `git diff --check` no informó errores. Estas comprobaciones no son la suite integral ni prueban hardware físico.

Los manifiestos e instantánea parcial v45 (`evidencias/t006/README-v45.md`, evidencia retirada) preservan los registros, capturas, binarios relevantes y fuentes seleccionadas, sin sobrescribir v27/v40. El manifiesto v40 se revalidó 68/68; el 46/46 del v27 sigue siendo histórico (hoy 34 coinciden, 11 cambiaron y una imagen falta). Las imágenes de disco bajo `build/` son transitorias y **no** están dentro de la instantánea persistente.

## Build incremental coherente y limpieza del workspace (6 de noviembre, v46)

La diferencia v44/v45 se localizó en el ELF de fallback: la build completa
compilaba el kernel con el `hello.elf` mínimo de 256 bytes y después reemplazaba
esa misma ruta por el binario de userland de 17 576 bytes. Una compilación
posterior de sólo kernel embebía el segundo. Los dos hashes del
diagnóstico v45 (`evidencias/t006/kernel-hello-diagnostico-v45.log`, evidencia retirada) son reales;
la diferencia observada no certifica que esa fuera la única diferencia entre
los binarios.

Se separó la entrada del fallback a `build/hello-kernel-fallback.elf` y se
genera desde `mkhello.py` al inicio de `build_kernel()`, tanto en la build
completa como en `solo_kernel.py`. El `hello.elf` de userland queda independiente.
El generador escribe en un temporal y sólo reemplaza el fallback si cambian los
bytes; un error no destruye el anterior. Cinco pruebas de anfitrión (`evidencias/t006/fallback-v46-unittest.log`, evidencia retirada)
cubren separación, mtime estable, reparación de corrupción, fallo/temporal y
orden de ejecución.

**A/B medido en este entorno, no garantía general de reproducibilidad:** el
kernel incremental antes de la build, el de la build completa (`evidencias/t006/fallback-v46-build-completa.log`, evidencia retirada)
y el incremental después (`evidencias/t006/fallback-v46-build-solo-despues.log`, evidencia retirada)
coincidieron byte a byte y tuvieron SHA-256
`3bc29efae240e7ce3964a8412458e302dd6875f73497e03a85dccb8bed32db34`.
La build completa reutilizó artefactos, terminó **RC 0 en 46,3 s**, y dejó el
hello de userland con SHA `c64c6bde…` mientras el fallback mínimo mantuvo SHA
`6f5cabd3…`. No se han probado dos builds limpias, otros toolchains ni otros
entornos. El kernel v46 difiere del v45 y se volvió a probar, en lugar de
atribuirle automáticamente los resultados anteriores.

El kernel v46 se inyectó en copias de los rootfs v45, con verificación desde
LBA 68 (procedencia (`evidencias/t006/procedencia-v46.log`, evidencia retirada)). En QEMU/BIOS
pasaron **17 sondas dirigidas**: las nueve de señales, sockets, `fork`,
`select` y memfd; y DRM flip, mremap, DRM, AF_UNIX, Weston, modetest, kmscube
y GTK4 (núcleo (`evidencias/t006/pruebas-nucleo-v46-resumen.log`, evidencia retirada),
gráficos/clientes (`evidencias/t006/regresiones-v46-resumen.log`, evidencia retirada)). La
captura de kmscube (`evidencias/t006/kmscube-v46.png`, evidencia retirada) se tomó con QMP pausado
y el líder vivo; luego éste salió 0. GTK4 compuso el primer frame en 43,844 s,
Ctrl+D lo cambió y Ctrl+Q terminó con status 0. No son pruebas limpias de
instalación, suite integral, vsync físico ni validación de hardware.

Para respetar el presupuesto del workspace, 26 logs antiguos sin referencias
por nombre se guardaron en gzip y se cotejaron sus hashes sin perder contenido;
se eliminaron imágenes generadas intermedias y se preservaron los kernels de
control v41–v43 en un archivo comprimido. Los manifiestos v40 y v45 siguen
verificando 68/68 y 267/267, respectivamente. Detalle, recuperación y
verificación (`evidencias/t006/README-limpieza-2026-11-06.md`, evidencia retirada). `build/` sigue
siendo transitorio y no se incluye en el snapshot persistente.

## `rt_sigaction` Linux, construcción convergente y revalidación (v47–v48)

T-006 continúa **en curso**. La ABI Linux x86-64 de `rt_sigaction` ya no usa
la estructura nativa de 24 bytes: adapta cuatro campos de 8 bytes
(`handler`, `flags`, `restorer`, máscara), exige `sigsetsize=8` y traduce la
máscara. Conserva el restorer por señal y lo copia en `fork`/`clone`; al
entregar usa el restorer no nulo cuando se indicó `SA_RESTORER`, o el
trampolín Portix en los demás casos. La syscall Linux 15 no recibe un puntero
como argumento: busca el frame a partir de la pila. `SIGKILL`/`SIGSTOP` se
pueden consultar, pero no cambiar. El frame sigue siendo **interno Portix**;
no se promete una implementación completa de `siginfo`/`ucontext`, flags,
concurrencia ni todos los restorers.

La sonda cruda [`t006_sigaction_linux.c`](../../scripts/sondas/t006_sigaction_linux.c)
utiliza el **mismo ELF** estático en Linux y Portix, SHA-256 `bc2da889…`. En el
control v46 (`evidencias/t006/sigaction-v46-control.log`, evidencia retirada), los casos de tamaño y
layout fallaron con líder 41 y 42; el anfitrión y v47 (`evidencias/t006/sigaction-v47.log`, evidencia retirada)
pasaron tamaño/EFAULT, layout/alias, handler/restorer, máscara y herencia por
`fork`. El restorer dirigido deja RDI no nulo antes de la syscall 15.
Una segunda sonda es un ELF **dinámico glibc real**: consulta e instala un
handler, comprueba la máscara dentro y después del handler, repite en el hijo y
verifica `SIG_IGN`. Pasó en el anfitrión (`evidencias/t006/sigaction-glibc-host.log`, evidencia retirada),
en v47 (`evidencias/t006/sigaction-glibc-v47.log`, evidencia retirada) y en
v48 (`evidencias/t006/sigaction_glibc-v48.log`, evidencia retirada), con dos retornos de señal
por syscall y líderes 0. Esto prueba **ese caso simple**, no una certificación
general del restorer de libc. Las cuatro sondas de espera/socket se ejecutaron
además con disposición Linux, además de las variantes nativas anteriores.

Al comprobar la compilación se encontró un **segundo ciclo distinto del ELF
fallback**: el instalador embebe `build/stage2.bin`, pero antes se compilaba
el kernel *antes* de regenerar ese stage2 con el tamaño del propio kernel. El
control v47 (`evidencias/t006/kernel-stage2-v47-control.log`, evidencia retirada) encontró en el
kernel incremental el stage2 v46 (6562 sectores), mientras el stage2 exterior
cargaba 6628; la build completa posterior embebió el nuevo. Ambos kernels
medían lo mismo y diferían en nueve bytes, exactamente los nueve bytes de sus
stage2. **No se ejecutó el instalador**, así que este control demuestra un
payload desactualizado, no una instalación fallida observada.

`build_kernel_y_stage2()` ahora recompila hasta que el stage2 de entrada y el
generado coincidan; además exige encontrar ese payload en `kernel.bin`. Aborta
si no converge en cuatro pasadas. NASM escribe en temporal y no reemplaza el
stage2 anterior si falla o tiene tamaño erróneo; si los bytes no cambian,
conserva su mtime. Ambos caminos, `build.py` y `solo_kernel.py`, usan el mismo
ciclo. Las pruebas unitarias (`evidencias/t006/stage2-v48-unittest-final.log`, evidencia retirada)
incluyen ausencia, oscilación, payload obsoleto, preservación ante fallos y
mtime estable. También se reforzó la sonda AF_UNIX para exigir **salida 0 del
líder**, no sólo un marcador o la salida del hijo; seis controles negativos y
el resultado QEMU (`evidencias/t006/unix-v48-final.log`, evidencia retirada) pasan.

Tras renovarse el sandbox se reconstruyeron `build/` y los `target`; se sembró
sólo el stage2 v46 extraído de la instantánea como control. La primera
build (`evidencias/t006/stage2-v48-build-completa.log`, evidencia retirada) terminó en `SIGKILL` al
compilar `core`; `/tmp` estaba casi lleno en tmpfs, sin que se haya confirmado
la causa del SIGKILL. Con toolchain en disco y `CARGO_BUILD_JOBS=1`, el
reintento (`evidencias/t006/stage2-v48-build-reintento.log`, evidencia retirada) completó la build
RC 0 y convergió en dos pasadas a 6629 sectores. El kernel v48 es
`8b968c636f35a184aa3b813350ccfee0d77d73a5db10467249ba58fe2a97cbc7`, el
stage2 `858782c6c9b6023a724341e4b3b03dd32cc36e327e0705756d955faadbd76e78`;
la compilación sólo kernel posterior (`evidencias/t006/stage2-v48-build-solo-final.log`, evidencia retirada)
coincidió byte a byte reutilizando artefactos. No se afirman dos builds limpias
independientes ni reproducibilidad entre entornos. El primer intento de
verificar el MBR completo falló porque la build inserta la tabla de particiones;
la verificación corregida (`evidencias/t006/procedencia-v48.log`, evidencia retirada) comparó código
0–445 y firma, stage2 y kernel desde LBA 68.

Sobre ese kernel, con imágenes nuevas construidas desde el rootfs base e
instalaciones Debian por etapas, pasaron **23 ejecuciones dirigidas
QEMU/BIOS**: las 17 regresiones previas, cuatro variantes con disposición
Linux y las sondas cruda y glibc de `sigaction`. Cada resultado y su imagen
están en el resumen global (`evidencias/t006/v48-resumen-global.log`, evidencia retirada); los
cinco payloads de kernel y stage2 se compararon con las imágenes en
procedencia (`evidencias/t006/procedencia-v48-gtk4.log`, evidencia retirada). El ELF oficial de
`kmscube` produjo el cubo (`evidencias/t006/kmscube-v48.png`, evidencia retirada) con QMP pausado y
PID líder 52 aún vivo, 686 colores, `Rendered 1 frames` y líder 0; un worker
salió 137 durante `exit_group`. GTK4 compuso su primer frame en 24,319 s;
Ctrl+D (`evidencias/t006/gtk4-v48-dark.png`, evidencia retirada) cambió el frame y Ctrl+Q cerró el
cliente con status 0. Las imágenes temporales no se incluyen en el snapshot.

No se ocultó el primer intento de `sigaction` v48: no arrancó PID 1 por
`ATA: ningun drive detectado`, por lo que el fixture **no se ejecutó**
(log (`evidencias/t006/sigaction-v48.log`, evidencia retirada), serie (`evidencias/t006/sigaction-v48-serial.log`, evidencia retirada));
el reintento (`evidencias/t006/sigaction-v48-reintento.log`, evidencia retirada) pasó. Un muestreo
posterior alternado de 8 arranques por imagen base/Debian alcanzó PID 1 en
**8/8 y 8/8** con hashes intactos (registro (`evidencias/t006/arranque-ab-v48.log`, evidencia retirada));
no explica ni descarta la intermitencia. En el anfitrión,
`check_repo.py` (`evidencias/t006/check-repo-v48.log`, evidencia retirada) ejecutó **327 pruebas, con
4 omitidas**, auditoría sin hallazgos (1941 pendientes) y enlaces correctos;
39 unittest focalizados y `git diff --check` también pasaron
(detalle (`evidencias/t006/verificaciones-host-v48.log`, evidencia retirada)). La
instantánea parcial y manifiesto v48 (`evidencias/t006/README-v48.md`, evidencia retirada) conservan
fuentes, pruebas, payloads y trazas; no equivalen a discos completos.

## `SA_RESETHAND` con controles de host y QEMU (v49, 6 de noviembre)

El ELF estático Linux x86-64 [`t006_sigreset.c`](../../scripts/sondas/t006_sigreset.c)
(SHA-256 `589f598b63e92a6eace61211c64716ddb2ba5f45115149b673adb73f7ab43837`)
pasó en el anfitrión (`evidencias/t006/sigreset-host-v49.log`, evidencia retirada). El kernel v48
exacto (`8b968c63…`) reprodujo cuatro fallos independientes, con los códigos del
líder esperados **51/52/53/54**: la consulta dentro del handler aún veía la
acción anterior; la segunda señal se capturaba en vez de terminar al hijo; con
`SA_NODEFER` el handler reingresaba; y el handler de una excepción `SIGSEGV`
aún veía la acción anterior. Se exigieron marcadores específicos y, para los
últimos tres, el estado de salida del hijo. El control (`evidencias/t006/sigreset-v49-control-v48.log`, evidencia retirada)
y su revalidación (`evidencias/t006/sigreset-v49-control-revalidacion.log`, evidencia retirada)
tienen RC 0 por reproducir esos fallos, **no** porque v48 los resuelva.

`setup_user_handler` restablece ahora únicamente el handler a `SIG_DFL` antes
de entrar en Ring 3, tanto para señales pendientes como para la ruta de
excepciones, conservando flags, máscara y restorer consultables. No pisa una
acción distinta que se hubiese registrado mientras se preparaba el frame. En
v49 pasaron `inspect`, `repeat`, `nodefer`, `fault` y `all`, primero con
imagen inyectada (`evidencias/t006/sigreset-v49.log`, evidencia retirada) y después con
imagen completa (`evidencias/t006/sigreset-v49-completa.log`, evidencia retirada); otra pasada de
esta última preservó el disco para comprobar los bytes. La comparación posterior
extrajo de ext2 el fixture de control y candidato y ambos coincidieron byte a
byte con el anfitrión (verificación (`evidencias/t006/sigreset-v49-integridad-guest.log`, evidencia retirada)).
La prueba de excepción verifica el valor de la disposición antes de que el
handler salga, no un `ucontext` Linux completo ni la recuperación de la falta.

El primer arnés rechazó el control `repeat` porque el log de `wait4` registra el
estado desplazado y no el argumento crudo de `exit`; quedó
conservado (`evidencias/t006/sigreset-v49-control-v48-harness-inicial.log`, evidencia retirada), se
corrigió la comparación y nueve unittest del arnés pasaron. La primera inyección
no se ejecutó por permisos del script; el reintento con `bash` y la inspección de
LBA pasaron. Un primer `debugfs` tampoco estaba en PATH; la verificación con ruta
absoluta pasó. Ninguno de esos intentos iniciales se presenta como éxito.

El kernel corregido (`169fae4bc551de726d80dd0295a06beb08bb487cbc0083c5dd6dabdbd3c1a89f`,
3 395 376 B/6632 sectores) y el stage2 (`7a726c6ba0b9a6b20fdefaa7bb1bd7d885a432e06056a2a9a503339b7e2a1008`)
convergieron en dos pasadas; un incremental posterior y la build completa
incremental dieron ambos binarios idénticos. Se comprobó el stage2 embebido y
los payloads desde LBA 1/68 en las imágenes de prueba. No son dos builds limpias
independientes ni una ejecución del instalador.

Sobre v49 pasaron **26 invocaciones dirigidas QEMU/BIOS**, enumeradas en el
resumen (`evidencias/t006/v49-resumen-global.log`, evidencia retirada): la nueva sonda en tres
pasadas, 15 regresiones estáticas, cuatro glibc, Weston, `modetest`, `kmscube`
y GTK4. El cubo (`evidencias/t006/kmscube-v49.png`, evidencia retirada) se capturó con el líder
vivo y QMP pausado (686 colores); después informó `Rendered 1 frames` y el
líder salió 0, mientras un worker recibió 137 en `exit_group`. GTK4 mostró un
primer frame en 19,316 s, cambió de tema (`evidencias/t006/gtk4-v49-dark.png`, evidencia retirada)
con Ctrl+D y cerró 0 con Ctrl+Q. Esto no demuestra vsync ni compatibilidad
general. Los discos se eliminan tras verificar sus hashes para respetar el
límite del workspace. El README v49 (`evidencias/t006/README-v49.md`, evidencia retirada) describe
el snapshot parcial, los manifiestos y cómo repetir las pruebas.

Tras la limpieza, `check_repo.py` (`evidencias/t006/check-repo-v49-poslimpieza.log`, evidencia retirada)
ejecutó **336 pruebas con 4 omitidas**, auditoría sin hallazgos (1941 pendientes)
y comprobación de enlaces; los `[FAIL]` intercalados en el log son salidas de
casos negativos de los propios unittest, no fallos globales. Otras 40 pruebas
focalizadas, `git diff --check` y sintaxis de scripts pasaron
(detalle (`evidencias/t006/verificaciones-host-v49-poslimpieza.log`, evidencia retirada)). Los
manifiestos históricos v40, v45, v46 y v48 siguen verificando completos. El
registro de limpieza (`evidencias/t006/limpieza-v49-workspace.log`, evidencia retirada) documenta el
espacio recuperado y la preservación de `.git`, fuentes y evidencias.

## `rt_sigsuspend` dirigido y cola de señales ignoradas — v50a–v50d

T-006 **sigue en curso**. Se corrigió la traducción de la máscara temporal de
Linux (bit N−1) a la ABI interna (bit N), conservando la máscara anterior
hasta `sigreturn` o el despacho de la acción por defecto. Se impide bloquear
`SIGKILL`/`SIGSTOP`; el bit 64 de Linux sigue siendo sólo sombra, **no entrega
la señal 64**. Una señal entregable despierta al proceso suspendido y las
ignoradas no deben hacerlo. El filtrado ahora recorre todas las ignoradas
pendientes, extrae cada instancia de la FIFO RT y, durante la suspensión,
descarta al llegar una ignorada desbloqueada sin ocuparla. Si está bloqueada
se conserva para una espera síncrona, que se comprobó con `sigtimedwait`.
Esta última política de descarte está acotada a la suspensión: no se afirma
corregida ni probada la política general fuera de ella.

Los controles conservan fallos concretos, **no son éxitos del kernel antiguo**:

| Control / prueba | Resultado observado |
|---|---|
| v49 raw, mismo ELF con padre e hijo fijados a una CPU | `size`/nativa 0; máscara Linux 42, despertar 43, ignorada 44 y acción mortal 45; las dos esperas defectuosas usaron alarma de seguridad. Control (`evidencias/t006/sigsuspend-v50-control.log`, evidencia retirada). |
| v49 glibc, misma afinidad | máscara 51 y despertar 52 por alarma. Control (`evidencias/t006/sigsuspend-glibc-v50-control.log`, evidencia retirada). Antes de fijar afinidad, el caso de despertar pasó con el hijo en la otra CPU; se conserva (`evidencias/t006/sigsuspend-glibc-v50-control-preafinidad.log`, evidencia retirada), por lo que no se presenta el fallo como universal. |
| v49 / v50a, ignoradas ya pendientes | v49: dos estándar interrumpieron antes de la alarma (61) y quedaron instancias RT en la cola (62). v50a: primera corregida, segunda aún falló (62). v49 (`evidencias/t006/sigsuspend-ignpend-v50-v49.log`, evidencia retirada), v50a (`evidencias/t006/sigsuspend-ignpend-v50a-revalidacion.log`, evidencia retirada). |
| v50b, ignorada RT recibida durante la espera | 40 envíos desde el hijo agotaron la FIFO (hijo 91, líder 63); las dos ignoradas **bloqueadas** sí fueron consumidas por `sigtimedwait`. Control estricto (`evidencias/t006/sigsuspend-ignarrival-v50c-control-v50b.log`, evidencia retirada). |
| v50c / v50d, corregido | ignoradas pendientes `multi`, `rtqueue`, `all`; ignorada al llegar; siete casos raw y tres glibc, líderes 0. Ignoradas pendientes (`evidencias/t006/sigsuspend-ignpend-v50d.log`, evidencia retirada), al llegar (`evidencias/t006/sigsuspend-ignarrival-v50d.log`, evidencia retirada), raw (`evidencias/t006/sigsuspend-v50d.log`, evidencia retirada), glibc (`evidencias/t006/sigsuspend-glibc-v50d.log`, evidencia retirada). |

El control v50b y el candidato v50c ejecutaron el **mismo ELF extraído de
ambos invitados y comparado con el host**
(integridad A/B (`evidencias/t006/sigsuspend-ignarrival-v50c-integridad-ab.log`, evidencia retirada));
la sonda exige READY, cesión al hijo concreto, estado de ambos y ausencia de
fallos ajenos. Los otros tres ELF del candidato también se extrajeron y
compararon (raw (`evidencias/t006/sigsuspend-v50d-integridad-guest.log`, evidencia retirada),
glibc (`evidencias/t006/sigsuspend-glibc-v50d-integridad-guest.log`, evidencia retirada)). La
reconstrucción v50d tras reanudarse la sesión produjo el mismo SHA-256 de kernel
que v50c (`a72e91fb4cee0b994b5ab3b91cdc1e5ea0d764783ad5c983a7e9404c9428e766`),
con imagen nueva `24db528c0dfcf659a6c8ae7774b4bff3646d6e8784c70afa2218fc600843dea1`.
El stage2 en LBA 1 y el kernel en LBA 68, así como el stage2 embebido, fueron
verificados. Una build completa recién reconstruida y un incremental posterior
coincidieron en este entorno; **no** se afirma reproducibilidad limpia general.
Al reanudarse faltaban `build/` y el intérprete temporal: tres intentos dieron
RC 127 **sin ejecutar QEMU**, conservados en sus logs v50c, y después se
reconstruyó (registro (`evidencias/t006/v50c-reanudacion-entorno.log`, evidencia retirada)).

En v50d se obtuvieron **28 invocaciones dirigidas QEMU/BIOS RC 0 y una fallida
adicional**: 4 sondas de `sigsuspend`, 16 categorías estáticas, cuatro glibc
y Weston, `modetest`, `kmscube` y GTK4. La primera sonda nativa de socket no
llegó a PID 1: `[ATA] ningun drive detectado`, RC 1
(serial (`evidencias/t006/sockeintr-v50d-serial.log`, evidencia retirada)); su
reintento (`evidencias/t006/sockeintr-v50d-reintento.log`, evidencia retirada) pasó. No se oculta
el intento fallido ni se considera resuelta la intermitencia. Las
regresiones estáticas (`evidencias/t006/regresiones-estaticas-v50d-resumen.log`, evidencia retirada)
y glibc (`evidencias/t006/regresiones-glibc-v50d-resumen.log`, evidencia retirada) están separadas.
`kmscube` oficial fue capturado con el líder vivo y QMP pausado, 686 colores,
y después salió 0 (captura (`evidencias/t006/kmscube-v50d.png`, evidencia retirada)); esto es copia
VBE software, no prueba de vsync físico. La instalación nueva de GTK4 produjo
un primer frame en 18,313 s, cambió de tema con Ctrl+D y cerró 0 con Ctrl+Q
(log (`evidencias/t006/gtk4-v50d-instalacion.log`, evidencia retirada)).

En cambio, la **instalación inicial GTK4 con v50a falló**: tras el primer frame
y el cambio de tema apareció `The futex facility returned an unexpected error
code`, SIGABRT/status 6 y sonda RC 2
(fallo (`evidencias/t006/gtk4-v50-instalacion.log`, evidencia retirada)). Dos repeticiones con v49
y dos con v50a sobre rootfs reutilizados pasaron; una instalación nueva con
v50b y otra con v50d también pasaron. No son suficientes para explicar la causa
ni descartar una intermitencia o una relación con el kernel. En host,
`check_repo.py` (`evidencias/t006/check-repo-v50d.log`, evidencia retirada) ejecutó 360 pruebas con
4 omitidas y la auditoría no tuvo hallazgos (1941 pendientes); otras 64 pruebas
focalizadas y 13 ejecuciones de fixtures Linux pasaron. Los `[FAIL]` intercalados
son casos negativos de los propios tests, no el resultado global. El
README v50d (`evidencias/t006/README-v50d.md`, evidencia retirada) reúne condiciones, controles,
snapshot parcial y límites.

## `poll`/`ppoll` y señales dirigidos — v51a–v51c

T-006 **sigue en curso**. El control v50d reprodujo seis fallos: timeout raw
sin actualizar, falta de `EINTR` con señal pendiente o recibida, y esperas
infinitas con `nfds=0` que retornaban 0, tanto en `poll` como en `ppoll`.
La primera corrección v51a todavía agotaba la FIFO con RT ignoradas durante
las esperas y conservaba instancias ignoradas ya pendientes; v51b corrigió
esos casos pero devolvía `EFAULT` para un timeout legible de solo lectura,
incluso cuando la señal debía despacharse. El kernel v51c pasó los cinco
fixtures raw/glibc, incluidas esas condiciones, sin afirmar atomicidad SMP.
Los controles conservaron códigos antiguos específicos y sus ELF fueron
comparados con los extraídos del invitado. Tabla A/B y hashes (`evidencias/t006/README-v51c.md`, evidencia retirada).

El núcleo compartido ahora espera con `nfds=0`, responde a señales entregables,
traduce la máscara temporal Linux y conserva/restaura la anterior, actualiza el
timeout raw con granularidad PIT y descarta señales ignoradas desbloqueadas
sólo durante `poll`/`ppoll` y `sigsuspend`. El test con `sigtimedwait` conserva
dos RT ignoradas **bloqueadas**; no se afirma una política general de señales
fuera de esas esperas. Glibc mantiene intacto el timeout de su llamador. En
v51c la ABI nativa `ppoll` todavía ignoraba su máscara; v52 la aborda abajo.

El candidato final pasó **33 invocaciones dirigidas QEMU/BIOS**: cinco sondas
`poll`/`ppoll`, 24 regresiones de señales, select, DRM y glibc, y cuatro
clientes oficiales. GTK4 (`evidencias/t006/gtk4-v51c-instalacion.log`, evidencia retirada) se instaló
de nuevo y cerró con status 0; kmscube estricto (`evidencias/t006/kmscube-v51c-estricto-reuse.log`, evidencia retirada)
se ejecutó sobre raíz reutilizada con líder vivo y QMP pausado. Un intento
adicional de kmscube dio RC 4 porque usó el lanzador antiguo CRLF y apareció
`user interrupted!`; el control v50d con ese mismo lanzador también falló y
la sonda estricta CR único pasó en ambas versiones. Se conserva el resultado
fallido y no se modifica su criterio. Detalle y limitaciones (`evidencias/t006/README-v51c.md`, evidencia retirada).
Las pruebas dirigidas no explican el aborto GTK4 v50a ni la intermitencia ATA.

## Máscara temporal de `ppoll` nativo — v52

La llamada nativa 170 aplica su `*const u64` opcional en representación interna
(bit N para señal N), sin argumento de tamaño, mediante el mismo mecanismo de
instalación/restauración que la syscall Linux. El `*const Timespec` nativo no
se modifica. En el control v51c (`evidencias/t006/ppoll-nativo-v52-control-v51c.log`, evidencia retirada)
el mismo ELF reprodujo seis fallos precisos: puntero de máscara ignorado,
pendiente no desbloqueada, bloqueo y desbloqueo asíncronos, agotamiento de
cola RT y acción fatal bloqueada. El perfil de control devuelve RC 0 por
**reconocer** esos fallos, no porque v51c los pase.

El candidato v52 (`evidencias/t006/ppoll-nativo-v52-candidato.log`, evidencia retirada) pasó diez
casos nativos y su combinación; el mismo ELF pasó en modo Linux en el anfitrión
y en QEMU, sobre control y candidato. Se contrastaron los ELF invitados y los
payloads en LBA 1/68; las raíces A/B eran idénticas antes de arrancar. Hubo
**32 invocaciones dirigidas QEMU/BIOS RC 0**: dos del fixture nuevo, cinco de
`poll`/`ppoll` anteriores, 21 regresiones de señales/sockets/select/glibc y
cuatro clientes reales. Una invocación glibc adicional terminó RC 1 **antes de
PID 1 por ATA ausente**; el fixture no corrió y el reintento pasó. Weston,
GTK4, modetest y kmscube se instalaron sucesivamente en copias, no en cuatro
raíces independientes; kmscube exigió CR único, QMP pausado y líder vivo.
Resultados, integridad y límites (`evidencias/t006/README-v52.md`, evidencia retirada).

## Pendientes sin afirmar cierre

1. Ampliar la ABI de señales Linux y nativa: `SA_RESETHAND`, `rt_sigsuspend` y `ppoll` sólo cubren los casos dirigidos indicados; el layout de `rt_sigaction` y un restorer simple de glibc pasan los casos dirigidos, pero `SA_SIGINFO`/`ucontext`, otros flags y restorers y la compatibilidad general no están certificados. Se conserva el bit de máscara 64, pero se rechaza su disposición y no se entrega esa señal; `rt_sigtimedwait` limita la espera a 10 s. Ampliar pruebas de `poll`/`ppoll` y `select`/`pselect`, parada/continuación, cambios concurrentes de máscara y atomicidad SMP; los casos dirigidos no las garantizan.
2. Ampliar el lifetime y aislamiento DRM, layouts y modificadores. Evaluar presentación/vblank real, PRIME/dmabuf, atomic KMS, múltiples salidas, aceleración y Virgl con controladores y hardware apropiados. La copia software no demuestra vsync físico ni ausencia de tearing.
3. Ampliar cobertura de toolkits y Wayland, GTK4/terminal; ejecutar la suite integral BIOS/UEFI y pruebas en hardware físico antes de cualquier certificación más amplia. Los estados DRM/VirtIO estáticos anteriores no cuentan como evidencia de hardware.
4. Investigar la intermitencia de detección ATA/PID 1, observada de nuevo en v48; los muestreos 8+8 no demuestran que esté resuelta. Probar el instalador de disco y ampliar la reproducibilidad: la convergencia comprueba el stage2 embebido, no equivale a una instalación real ni a builds limpias en distintos entornos.
5. Si se recuperan los artefactos originales v27, volver a contrastar su manifiesto histórico sin sobrescribirlo; hoy doce de sus rutas ya no reproducen esa verificación.

Limitaciones conocidas: `wl_seat` anuncia teclado y puntero, pero la keymap es US fija; las órdenes de la sonda se escriben por UART y Ctrl+C se inyecta como tecla PS/2 mediante QMP, sin probar hardware/USB físico. VINTR quedó validado con la configuración termios predeterminada, no como disciplina termios completa. El foco automático inicial, su recuperación con Tab y el ciclo Weston → nativo → Weston por clic están medidos; no se ha certificado recorte por solape ni foco entre varios clientes Wayland. `xdg_surface.set_window_geometry` y `wl_shm_pool.resize` todavía no tienen implementación completa. Fontconfig sigue emitiendo avisos de configuración aunque la captura demuestra glifos, salida del shell y comandos con la alternativa cargada. El `MAP_FIXED` escriturable sobre memfd sigue rechazado con `EINVAL`; el camino dirigido que pasó no lo requiere. Los clientes dirigidos `weston-simple-shm`, `weston-terminal` y `gtk4-widget-factory` no equivalen a compatibilidad Wayland/GTK general.

## Regresión T-006 sobre kernel certificado (2026-11-21)

Imagen: `build/dist/portix.img` reconstruida con `build.py` sobre el árbol
`a902a5a` (kernel+userland certificados 3857/3857/0 × 2). Clientes Weston
14.0.2-1 (SHA verificados) y DRM reconstruidos con `preparar_t006_weston.sh` /
`preparar_t006_drm_clients.sh`; `portix-wl` y `portix-wm` recompilados
(`build/rootfs-ext2/bin/` → `build/packages/`).

**Verificado en esta pasada** (log `/home/user/sonda_t006.log`, capturas
`/home/user/t006_wm_terminal*.png`):
- `[T006-WM-READY] AF_UNIX /tmp/wayland-0 wl_shm+xdg-shell` — el servidor embebido
  de `portix-wm` acepta clientes Debian sin modificar.
- `[T006-WM-CLIENT] Debian weston-terminal pid=63` — cliente real de Debian.
- `[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=0`
  (`frames_observados=4`, buffers no uniformes) — composición wl_shm real.
- Teclado XKB → PTY → `/bin/sh` real: 55 teclas, `echo t006-pty-ok > /tmp/t006-keyboard`
  verificado con `cat` tras el cierre. El shell de la captura muestra `uname`,
  `calc 42 + 58` → `100` y el `echo` final.

**NO verificado — cierre natural por wl_pointer**: la sonda pulsa coordenadas
fijas del botón de cierre (sign_close) y el escritorio CHRONOS actual coloca las
ventanas de forma no determinista entre arranques (modo Shell con la ventana en
(105,45) vs modo FLOAT con la ventana en (355,205), ventanas del sistema
apareciendo tras el arranque): el clic no acierta el botón ni se observa
`[T006-DISCONNECT]`. La mecánica wl_pointer (press/release, foco por clic) sí
responde. Pendiente: localizar el botón dinámicamente (screendump + detección del
punto rojo de cierre) o estabilizar la colocación de ventanas del WM; NO fijar
coordenadas nuevas a ciegas.

**Gaps históricos sin cambio**: vsync físico, GPU real, atomic KMS, PRIME/dmabuf,
Virgl real, hardware físico. `sonda_t006_wayland.py` adaptada al contrato POSIX
de mkdir (éxito silencioso, verificación con `ls`) y con el clic de cierre
documentado como dependiente del layout.

### 2026-11-21 (madrugada del 22) — cierre natural por wl_pointer VERIFICADO; cortes Wayland y DRM PASS

El cierre por puntero quedó verificado sin fijar coordenadas a ciegas, con
localización dinámica del botón y evidencia por partida doble:

1. **Sonda de superficie calibrada**: un clic de sonda dentro del contenido de
   Weston produce `[T006-BUTTON] state=1 x=… y=…` con las coordenadas **locales**
   de la superficie (`portix-wl/src/real.rs:866`); el origen de la superficie se
   deduce en cada arranque (`origen = clic_abs − (lx,ly)` → (342,220) estable en
   los últimos runs). Los candidatos de clic se derivan de ese origen: el `[X]`
   gris de la decoración del cliente (medido en captura real en (600,266) =
   local (258,46)) y el cuadrado rojo con X del marco de `portix-wm`.
2. **Cierre efectivo por el marco del WM** (primeros candidatos): la ventana del
   cliente desaparece tras los clics (verificado con `screendump` posterior, que
   ya no muestra la decoración gris), `[T006-CLIENT] pid=63 status=0` y
   `[T006-WM-CLIENT] finalizado status=0` aparecen en el log. El marcador puede
   llegar **fuera de las ventanas de espera** del arnés (decenas de segundos), de
   modo que el veredicto se fija de forma **determinista** sobre el log y la
   captura previa a la reserva `q` (la `q` de reserva ya no se envía si el
   puntero cerró, y antes se colaba en el shell serie corrompiendo la
   verificación posterior con un fantasma `q` → "qrun").
3. **Resultados** (`sonda_t006.log`): `[PASS] T-006 terminal: teclado ejecutó
   comandos y wl_pointer cerró weston-terminal con status 0` — 4 frames wl_shm
   reales, 55 teclas con hash no uniforme, foco por clic verificado, Ctrl+C
   (PS/2 → VINTR/SIGINT), `puntero press/release` con `[T006-BUTTON]` state=1/0,
   comandos con efecto real verificado tras el cierre, archivos del shell PTY,
   keymap XKB, recursos `sign_*.png`.
4. **Corte DRM (`sonda_t006_drm.py`)**: `[T006-DRM-PASS] version=1 resources=1
   dumb=1 shared=2 scanout=1 lifetime=1` + `[T006-DRM-SCANOUT-READY] shared=2
   quadrants=4` + `PROC: exit … code=0` → `[PASS] DRM dumb buffer compartido y
   scanout VBE`. Binario del invitado `build/packages/t006-drm` regenerado con
   `scripts/preparar_t006_sondas.sh` (31 fixtures).

**Mecánica del cierre (para regresiones futuras)**: la decoración del cliente es
la de Weston (`sign_close.png` en `/usr/share/weston/`), con `[−] [□] [X]` en el
extremo derecho de su barra de título; el cierre del **marco** de `portix-wm`
(cuadrado rojo con X de la esquina superior derecha de la ventana) también cuenta
como cierre natural por `wl_pointer` (es la superficie del compositor). El clic
histórico de nov (602,267) acertaba la zona pero se resolvía como **drag** (el
ratón se movía durante el press) y el cliente no cerraba: un clic válido exige
press+release en el mismo punto (`mouse_click_at`).

**Intermitencia arrastrada (sin cambio de arnés)**: las 55 teclas se envían
carácter a carácter por UART y un carácter fantasma puede adelantarse a la línea
(`qrun`); la mitigación vigente es `ctrl_u` (limpia la línea) antes de cada
verificación serie. Queda pendiente la causa raíz del fantasma.
