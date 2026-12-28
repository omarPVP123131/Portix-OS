# RFC-0027 · Sistema diario en escritorio: persistencia, kit de apps y hardware reconocible

- **Estado:** Aprobada (2026-12-28: el usuario encarga anotar las dos rutas de producto en tickets y abrir sus RFC)
- **Etapa:** producto
- **Depende de:** RFC-0003 (orden de trabajo), RFC-0015 (escritorio único), RFC-0016 (DOOM), RFC-0022 (hardware físico)
- **Tickets:** T-294, T-295 (apoyados en T-113, T-121, T-182, T-183, T-184, T-194, T-230, T-290 … T-293)
- **Sustituye / absorbe:** —
- **Creada:** 2026-12-28 · **Última revisión:** 2026-12-28

## Resumen

Portix como sistema diario de escritorio: instalarlo en un disco y que lo instalado sobreviva al apagado,
un kit de apps por defecto en un comando y hardware reconocible más allá de QEMU. No adelanta a las
etapas A–C de seguridad, que van antes (RFC-0003).

## Problema

Medido y escrito hoy en el repo:

- **Lo instalado se pierde al apagar si no hay disco de persistencia** (`readme.md`, sección DOOM): la
  imagen es efímera por defecto; no hay instalación a disco de principio a fin (hay órdenes sueltas en
  T-121, etapa F, P3).
- **El escritorio único está decidido pero no cerrado:** `portix-wm` ya iguala al del núcleo (T-111,
  T-112 hechos), pero quedan el pulido de producto: decoraciones GTK4 (T-182), locale UTF-8 (T-183),
  modos de pantalla (T-194) y mover las comprobaciones de la interfaz del núcleo (T-113).
- **Sin sonido:** `/dev/dsp` descarta las muestras y no llegan al controlador HDA (T-184, Listo);
  DOOM y cualquier app van mudas (RFC-0016).
- **Sin navegador:** T-230 sigue «En espera» P3; el escritorio no trae trabajo diario que hacer.
- **Red solo e1000 con sondeo:** virtio-net sigue en `kernel-polling` (T-290), la IRQ no se delega
  (T-291) y ATA/USB en Ring 3 están en cola (T-292, T-293). El hardware físico no se prueba de forma
  sistemática (etapa F, RFC-0022).

## Propuesta

Decidida por el usuario el 2026-12-28 (ver «Decisiones»), en este orden tras cerrar las etapas A–C:

1. **PC virtual permanente (T-294):** instalación a disco de principio a fin sobre las órdenes
   `instalar`/`persistencia` de T-121. Al reiniciar, el sistema, los paquetes de `pkg` y `/home` siguen.
2. **Kit de apps por defecto (T-295):** navegador (elección en T-230 al empezar), visor de imágenes y
   reproductor multimedia instalables en un comando desde el escritorio, con paquetes firmados.
3. **Pulir el escritorio único:** cerrar lo ya ticketado —T-182, T-183, T-194, T-113— y el sonido
   (T-184) para que DOOM (RFC-0016) y las apps suenen.
4. **Hardware reconocible:** T-290 (virtio-net), T-291 (IRQ real), T-292 (ATA), T-293 (USB) y la
   prueba sistemática en físico de la etapa F (RFC-0022).

**No-objetivos:** no adelantar este trabajo a las etapas A–C (RFC-0003: el producto espera a cerrar
la B); no elegir navegador en esta RFC (se decide en T-230 con su RFC si hace falta).

## Alternativas consideradas

- **Seguir como VM efímera de demo:** rechazada como techo: sin persistencia no hay hábito de uso diario.
- **Instalador gráfico completo desde el primer día:** se deja para después de T-294; primero el camino
  de consola que ya insinúa T-121, medible en la CI con un reinicio real.

## Preguntas para el usuario

- **Navegador:** ¿de Debian (Firefox ESR / Chromium vía `pkg`) o propio? (Se decide al empezar T-230.)
- **Instalador:** ¿consola primero (T-294) y gráfico después, o al revés?

## Decisiones

- **2026-12-28 · El usuario abre esta ruta** tras certificarse T-145 (3331/3331/0 en la run 52380684205): «anota todo en
  tickets, abre sus RFC y trabaja la ruta que consideres de mayor prioridad». La prioridad asignada va
  al tronco común (etapa A, T-153 y T-157); esta ruta queda anotada en «En espera» hasta cerrar B.

## Criterio de aceptación

- T-294: instalación en disco vacío verificada en la CI con reinicio: conserva sistema, paquetes y `/home`.
- T-295: un comando deja navegador, visor y reproductor funcionando con red real; desinstala limpio.
- Pulido: T-182, T-183, T-194 y T-184 hechos y certificados con la completa.
- Hardware: T-290 … T-293 hechos; informe de la etapa F sobre al menos una máquina física.

## Historial

| Fecha | Cambio |
|---|---|
| 2026-12-28 | Apertura de la RFC y anotación de T-294, T-295 tras la certificación de T-145 (run 52380684205) |
