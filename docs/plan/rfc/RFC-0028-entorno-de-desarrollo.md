# RFC-0028 · Entorno de desarrollo en Portix: toolchain llave en mano y compatibilidad medida

- **Estado:** Aprobada (2026-12-28: el usuario encarga anotar las dos rutas de producto en tickets y abrir sus RFC)
- **Etapa:** producto
- **Depende de:** RFC-0003 (orden de trabajo), RFC-0012 (modelo de dos ABI), RFC-0019 (compatibilidad medida), RFC-0008 y RFC-0013 (etapa D)
- **Tickets:** T-296 (apoyado en T-092, T-101, T-128, T-152, T-168, T-169)
- **Sustituye / absorbe:** —
- **Creada:** 2026-12-28 · **Última revisión:** 2026-12-28

## Resumen

Que un programador compile, ejecute y depure *dentro* de Portix: su toolchain en un comando, la ABI
creciendo donde duele al compilar y la compatibilidad medida y publicada (LTP). Se apoya en las
etapas A–D; no las adelanta.

## Problema

Medido y escrito hoy en el repo:

- **Montar el entorno es manual:** la guía pide órdenes sueltas de `pkg deb-add` (`QUICKSTART.md`);
  no hay depurador en el sistema base (sin `gdb` en `userland/bin/`) ni un conjunto «desarrollo» cerrado.
- **La ABI se queda corta al compilar:** el generador de `docs/ABI_SYSCALLS.md` cuenta 182 syscalls
  de Linux sin implementar (38 de prioridad alta); hay fallos medidos compilando con gcc dentro del
  sistema (T-092, `posix_spawn` intermitente, Listo) y huecos de credenciales (T-152, Listo).
- **Rendimiento sin medir como requisito:** la etapa D (fin del cerrojo grande, RFC-0008) es la que
  hará viable compilar dentro; la línea base con KVM de la CI ya muestra cargas que no terminan.
- **Compatibilidad sin cifra pública:** LTP está ticketado (T-128, etapa F, «En espera») pero aún
  no hay un porcentaje publicado de «ejecuta Linux de verdad» (RFC-0019).

## Propuesta

Decidida por el usuario el 2026-12-28 (ver «Decisiones»), en este orden tras las etapas A–C:

1. **Toolchain en un comando (T-296):** gcc con cabeceras, Rust, git, make y depurador instalables
   con una sola orden desde el sistema ya instalado; la CI compila y ejecuta un «hola mundo» en C y
   otro en Rust *dentro* de la VM y depura el de C hasta un breakpoint.
2. **ABI donde duele:** antes que cobertura abstracta, los fallos medidos al compilar —T-092,
   T-152 (setuid/setgid), T-101 (IPC System V), T-168/T-169 (señales pidfd)— y las 38 syscalls de
   prioridad alta del generador de la ABI, en ese orden de dolor.
3. **Compatibilidad medida (T-128, RFC-0019):** LTP en la CI y cifra publicada con la lista de
   fallos priorizada; el porcentaje alimenta las prioridades del punto 2.
4. **Rendimiento (etapa D):** fin del cerrojo grande y objetos (RFC-0008, RFC-0013); la línea base
   con KVM es la medida que debe volverse verde de forma estable.

**No-objetivos:** no prometer compatibilidad binaria total (RFC-0019 manda: se mide y se publica);
no adelantar la etapa D a la A–C.

## Alternativas consideradas

- **Solo cobertura ABI sin toolchain:** rechazada: sin entorno cerrado no hay bucle de desarrollo que
  probar, y los fallos de ABI se descubren compilando de verdad.
- **Toolchain solo para desarrollo *sobre* Portix desde fuera (cross):** existe (`cargo-portix`,
  `portix-cc`) y se queda, pero no sustituye a desarrollar *dentro*.

## Preguntas para el usuario

- **Depurador:** ¿`gdb` de Debian (pesado, completo) o uno propio ligero tipo `strace` ampliado?
- **Orden:** ¿toolchain (T-296) antes que LTP (T-128), o al revés? La propuesta pone toolchain
  primero porque genera los fallos reales que LTP luego ordena.

## Decisiones

- **2026-12-28 · El usuario abre esta ruta** tras certificarse T-145 (3331/3331/0 en la run 52380684205): «anota todo en
  tickets, abre sus RFC y trabaja la ruta que consideres de mayor prioridad». La prioridad asignada va
  al tronco común (etapa A, T-153 y T-157); esta ruta queda anotada en «En espera».

## Criterio de aceptación

- T-296: un comando deja el entorno; la CI compila, ejecuta y depura C y Rust dentro de la VM.
- ABI: T-092 y T-152 cerrados; las 38 de prioridad alta implementadas o con ticket y motivo.
- T-128: LTP corre en la CI con porcentaje y lista de fallos publicados y enlazados desde el readme.
- Rendimiento: la línea base con KVM termina estable en varias runs seguidas (etapa D).

## Historial

| Fecha | Cambio |
|---|---|
| 2026-12-28 | Apertura de la RFC y anotación de T-296 tras la certificación de T-145 (run 52380684205) |
