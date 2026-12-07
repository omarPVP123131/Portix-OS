# Portix OS — Interfaz de usuario

> **Estado:** vigente · **Depende de:** [RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md) · **Revisado:** pendiente (T-150)

Desde la v2.1.1 el escritorio sigue el plan de [`ESCRITORIO.md`](ESCRITORIO.md): **simple y real**. Todo lo que se ve sale del sistema en ese momento; lo que era decorado se retiró y está apuntado en la sección 3 de ese documento. Este fichero describe cómo está hecho.

El escritorio vive en el núcleo (`kernel/src/ui/window/`) y se pinta en el framebuffer lineal (VESA en BIOS, GOP en UEFI) a 1024×768. Ya está decidido que sale del núcleo: el escritorio será `portix-wm`, en Ring 3 y reiniciable, y el núcleo se queda con una consola de texto ([RFC-0015](plan/rfc/RFC-0015-escritorio-unico.md), T-112, después de la etapa B). Las reglas del escritorio están en esa RFC.

## Pantalla

| Zona | Contenido | Fuente del dato |
|---|---|---|
| Barra superior (28 px) | Botón **Portix**, fecha y hora, estado de red, «Teclado: US» | RTC (`time/rtc.rs`, en UTC: aún no hay zona horaria); `nic` y `net` («Red: IP», «Sin red» o «Sin tarjeta de red»); el núcleo sólo tiene la distribución estadounidense |
| Iconos | Terminal, Archivos, Editor, Calculadora, Monitor, Ayuda | Un clic abre; el segundo clic de un doble clic no relanza |
| Barra inferior (32 px) | Botón **Portix** y las ventanas abiertas, también las minimizadas | Clic: trae delante, o minimiza si ya estaba delante |
| Menú Portix | Los seis de arriba, **Consola de recuperación**, Reiniciar y Apagar | Reiniciar y Apagar piden un segundo clic en 5 s (ACPI, `drivers/bus/acpi.rs`) |

Las ventanas se arrastran por el título, se redimensionan por la esquina inferior derecha y tienen minimizar, maximizar y cerrar. Tab cambia de ventana (en el Editor inserta espacios) y Escape cierra el menú.

## Ventanas

- **Terminal** no es una ventana: abre GNU bash a pantalla completa (`ui/terminal_r3.rs`); `exit` o Ctrl+D vuelve al escritorio. También con Ctrl+Alt+T. Uso y límites en [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md).
- **Archivos**: lugares (carpeta personal, raíz, `/tmp` y `/portix/bin` si existen), Atrás y Subir. Doble clic o Intro abre: las carpetas se recorren, los ficheros de texto van al Editor y los programas de `/bin`, `/usr/bin`, `/sbin`, `/usr/sbin`, `/usr/local/bin` o `/portix/bin` se ejecutan en la terminal.
- **Editor**: texto plano hasta 512 KB, cursor con flechas o clic, Intro, Retroceso, Tab, rueda del ratón, **Guardar** (o Ctrl+S) y **Nuevo** (`/home/user/nota.txt`).
- **Calculadora**: enteros de 64 bits por teclado o con las teclas en pantalla; la división por cero avisa.
- **Monitor**, cuatro pestañas (teclas 1-4, flechas o clic):
  - *CPU*: marca (CPUID), núcleos en línea (`arch/smp.rs`), MHz del TSC calibrado, uso de CPU por programas (ticks del planificador con un proceso en ejecución, muestreado cada segundo), tiempo encendido y procesos activos.
  - *Memoria*: marcos de 4 KB del asignador físico (`mem/marcos.rs`): total, en uso, libre y pico.
  - *Procesos*: la tabla del planificador (pid, padre, estado, usuario, tiempo de CPU y nombre).
  - *Red*: tarjeta, estado, MAC, IP, máscara, pasarela, DNS, DHCP o fija, y paquetes recibidos y enviados.
- **Ayuda**: una pantalla para empezar. Se abre sola sólo en el primer arranque; al cerrarla se escribe `/var/lib/portix/ayuda-vista`.
- **Consola de recuperación** (sólo desde el menú): la terminal del núcleo con sus órdenes propias (`help`, `install`, `ps`, `free`…). Funciona aunque la raíz ext2 no monte.

## Código

| Fichero | Qué hace |
|---|---|
| `ui/window/types.rs` | Tipos (`Window`, `WindowManager`, `Accion`), constantes de geometría, menú y helpers de VFS y dibujo |
| `ui/window/mod.rs` | Creación, abrir, cerrar, foco, minimizar, maximizar y acciones del menú |
| `ui/window/render.rs` | Todo el pintado; exporta las medidas que usa `input.rs` para que clic y dibujo coincidan |
| `ui/window/input.rs` | Teclado y ratón |
| `ui/window/terminal_exec.rs` | Órdenes de la Consola de recuperación y paso de programas a la terminal real |
| `ui/window/verification.rs` | `test_ui`: recorre el escritorio con clics y teclas sintéticos (ver [`ESCRITORIO.md`](ESCRITORIO.md), sección 4) |

El bucle principal (`main.rs`) lee teclado y ratón PS/2, repinta cuando cambia algo y cada medio segundo (reloj y Monitor), y vuelca la región sucia al framebuffer a `RENDER_HZ`. Sin actividad duerme en `hlt` hasta la siguiente interrupción.

## Fuente

Mapa de bits 8×8 (`graphics/render/font.rs`), ASCII 32-127, con un paso de 9 px. Por eso los textos del escritorio van sin tildes ni eñes.
