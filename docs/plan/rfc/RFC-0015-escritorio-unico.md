# RFC-0015 · Escritorio único `portix-wm` y núcleo con solo consola de texto

- **Estado:** Aprobada (revisada el 2026-12-07: la justificación pasa de «modelo Linux» a la arquitectura híbrida de RFC-0002: escritorio en Ring 3, reiniciable)
- **Etapa:** producto (después de B, RFC-0003)
- **Depende de:** RFC-0002
- **Tickets:** T-111, T-112, T-113, T-194, T-227 … T-231, T-234, T-248, T-250, T-297
- **Sustituye / absorbe:** §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-07

## Resumen

Un solo escritorio, `portix-wm`, en Ring 3 y reiniciable, lanzado por `init`. El núcleo solo conserva una consola de texto para arranque y recuperación.

## Problema

Es una decisión anterior al plan maestro. Se incorporó sin cambiar su contenido, para que tenga una
sola fuente y un registro auditable. Origen: §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia.

## Decisión vigente

`portix-wm` es el único escritorio, lanzado por `init`; el núcleo conserva solo una consola de
texto (arranque, recuperación, `install`) con `Ctrl+Alt+F1`/`F2`. Antes, `portix-wm` necesita pty,
un editor que guarde y acceso a recuperación.

## Reglas del escritorio (aprobadas antes del plan, T-140)

El usuario aprobó estas reglas para la v2.1.1 (`docs/ESCRITORIO.md` §1, «simple y real») y están
aplicadas en `kernel/src/ui/window/` (las recorre `test_ui`). No contradicen al plan: valen para el
escritorio del núcleo de hoy y para `portix-wm` cuando lo sustituya. T-107 aplica la primera a
`portix-wm` (retira la ventana «Cliente externo»).

1. **Todo lo que se ve es real.** Una cifra, un estado o un botón sale del sistema en ese momento; si
   un dato no se puede medir, no se muestra, tampoco una cifra «de ejemplo».
2. **Un nombre claro por cosa**, sin siglas como etiqueta.
3. **Una sola terminal:** «Terminal» abre GNU bash; la terminal del núcleo es la Consola de
   recuperación y solo se abre desde el menú (con T-112 pasa a ser la consola de texto de arriba).
4. **Nada se abre solo**, salvo la Ayuda en el primer arranque.
5. **Sin jerga en pantalla:** tickets, ABI, `ENOSYS` o «Ring 3» van a la documentación.

## Revisión (2026-12-07)

Con la arquitectura híbrida (RFC-0002), el escritorio va en Ring 3 y es reiniciable. La decisión
no cambia; solo cambia su justificación, que deja de ser «modelo Linux».

## Preguntas para el usuario

Ninguna abierta.

## Decisiones

- **Antes del plan** · aprobada en §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia.
- **2026-12-07** · incorporada al plan maestro sin cambios (commit `a5db771`).
- **2026-12-07** · revisada: la justificación pasa de «modelo Linux» a la arquitectura híbrida de RFC-0002: escritorio en Ring 3, reiniciable.
- **2026-12-07 · Regla de T-140:** las cinco reglas de `ESCRITORIO.md` §1 se registran aquí como aprobadas antes del plan; `ESCRITORIO.md` y `UI.md` quedan como descripción y enlazan aquí.
- **2026-12-11 · Hallazgo de T-150:** el escritorio del núcleo fija 1024×768 (`ui/window/types.rs`) y `stage2` acepta otros cuatro modos VESA si el BIOS no da ese; el usuario eligió escribirlo en `GRAPHICS.md` y abrir T-194 (P3, con el producto).
- **2026-12-15 · Por alcance: primero pulir `portix-wm`, después Linux (decisión del usuario).**
  `portix-wm` iguala al escritorio del núcleo (T-111) y lo lanza `init` (T-112, tras el pid 1 real
  de T-166); gana fuente TrueType suavizada (T-227), tema propio (T-228) y teclado en español y
  latinoamericano (T-229); después, navegador (T-230) y volumen real (T-231). Los escritorios de
  Linux (RFC-0018) vienen después. Va justo después de las preocupaciones (RFC-0003).
- **2026-12-18 · T-111 en tres partes (decisión del usuario).** El editor que guarda es nano en la
  Terminal de `portix-wm`, que pasa a ser una terminal de verdad (pty), y no un editor gráfico propio.
  La recuperación e `install` van por un dispositivo del núcleo, `/dev/recuperacion` (solo root), con
  el programa `recuperacion` y dos entradas del menú. Cada parte lleva su commit: L1, la lógica de
  ventanas probada en el anfitrión (`ventanas.rs`, [evidencia](../../evidencias/t111/L1.md)); L2, la
  terminal con pty (bash y nano); L3, recuperación e instalación desde el menú.
- **2026-12-18 · T-111 L2 hecho.** La Terminal de `portix-wm` es bash en un pty (regla 3) y el
  «Editor de texto» es nano ([evidencia](../../evidencias/t111/L2.md)). Con la Terminal o el Editor
  delante todas las teclas son del programa. El escritorio usa las teclas de función: F5–F8
  escritorios, F9 mosaico, F11 siguiente ventana y F12 salir. Las elige la implementación: no se
  preguntaron.
- **2026-12-19 · T-111 L3 hecho; T-111 hecho.** El menú de `portix-wm` gana «Consola de recuperación»
  e «Instalar en un disco», que abren el programa `recuperacion` en la Terminal; este usa
  `/dev/recuperacion` (solo root). La instalación corre en un proceso hijo y el escritorio responde
  mientras copia ([evidencia](../../evidencias/t111/L3.md)). Con L1–L3, `portix-wm` iguala al
  escritorio del núcleo en terminal, editor y recuperación; que lo lance `init` es T-112.
- **2026-12-19 · T-112 en dos partes (decisiones del usuario).** L1: el escritorio del núcleo
  desaparece y la pantalla es la consola de texto a pantalla completa; la Ayuda del primer arranque
  pasa a `portix-wm`. L2: `init` lanza `portix-wm`; si muere, lo reinicia, y tras 3 fallos en un
  minuto aparece la consola con un mensaje y una orden para reintentar. **Ctrl+Alt+F1 es el
  escritorio y Ctrl+Alt+F2 la consola** (cambia el orden F1/F2 de la decisión vigente).
- **2026-12-19 · T-112 L1 hecho.** `kernel/src/ui/window/` se borra: el núcleo solo tiene la consola
  de texto a pantalla completa (`ui/terminal_r3.rs`), con el mismo intérprete VT que la Terminal de
  `portix-wm` (`ui/vt.rs`) y repintado por diferencias (`ui/vt_screen.rs`). Cuando un programa
  mapea el framebuffer, la consola deja de pintar y, al soltarlo, se repinta entera. La Ayuda es una
  ventana de `portix-wm`, que solo se abre sola en la sesión de `init` (`--sesion`) hasta que se
  cierra. `test_consola` sustituye a `test_ui` ([evidencia](../../evidencias/t112/L1.md)).
- **2026-12-19 · T-112 L2 hecho; T-112 hecho.** `init` abre `portix-wm --sesion` al arrancar y el
  núcleo lo registra como la sesión de escritorio (`kernel/src/ui/desktop.rs`). Ctrl+Alt+F2 para
  la sesión (SIGSTOP) y la consola de texto se repinta; Ctrl+Alt+F1 la reanuda (SIGCONT) y le
  devuelve la pantalla y el teclado. Si la sesión muere, `init` la abre otra vez; tras 3 fallos en
  un minuto deja la consola con el aviso y la orden `escritorio` lo intenta de nuevo. Si sale bien
  (F12 o «Salir»), `init` no la reabre. Si otro programa mapea el framebuffer (`run portix-wm`,
  DOOM desde la consola), la sesión se para mientras tanto. Para que `init` corra con la consola
  ociosa, un AP puede ejecutarlo ([evidencia](../../evidencias/t112/L2.md)).
- **2026-12-19 · Arreglo de L2 tras la CI.** Con el escritorio abierto desde el arranque, `portix-wm`
  tiene `/tmp/wayland-0` aunque esté parado. Un servidor de Wayland nuevo que borra la ruta y la
  vuelve a ligar se queda con ella, como en Linux. El bash de su Terminal ya no retrasa un tick a los
  procesos que se despiertan en su CPU ([evidencia](../../evidencias/t112/L2.md#arreglo-tras-la-ci)).

## Criterio de aceptación

Se cumple cuando sus tickets (T-111, T-112, T-113, T-227 … T-229, T-248, T-250) están en «Hecho», cada uno con su propio
criterio en [`TICKETS.md`](../TICKETS.md).

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `037d2a1` | plan: decisiones 2026-11-28 (3): cerradas todas las de dirección; RFC-0023 cambio en caliente |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; revisión actualizada (arquitectura híbrida) |
| `bfb57fd` | T-140: reglas del escritorio de `ESCRITORIO.md` §1 (aprobadas antes del plan) |
| `5e8ca00` | hallazgo de T-150: el escritorio del núcleo supone 1024×768; T-194 (P3) |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
