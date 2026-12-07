# RFC-0008 · Modelo de objetos y concurrencia (fin del cerrojo grande por diseño)

- **Estado:** En discusión
- **Etapa:** D
- **Depende de:** RFC-0006 (sin copias recuperables, quitar cerrojos abre paradas)
- **Tickets:** T-073 … T-077
- **Sustituye / absorbe:** `DISENO_NUCLEO.md` principios 4–5 y fase 2; el método de la 2.2.0 «quitar el BKL syscall por syscall», que queda **congelado**

## Problema

La 2.2.0 retiró el cerrojo grande de syscalls sueltas con casos especiales (intentos que
abortan y se repiten, marcas en la tabla de descriptores, reintentos de PTE). Funciona y mide
bien (`fallos` ×1,68, `stat` ×1,67 con dos CPU), pero cada excepción es una carrera posible.
En la 2.2.0 aparecieron dos (pánico de shootdown, fuga de la tabla de posiciones). Es el camino de Linux entre 1996 y 2011.

Además, el núcleo tiene fallos propios: descriptores que guardan una **ruta** (cada `read`
la vuelve a resolver), estructuras globales (`DIRFD_BASE`, procfs, devfs, la tabla de
procesos), mucho código con IF=0 y un `syscall/mod.rs` de 16 464 líneas.

## Propuesta

1. **Cada objeto con dueño y cerrojo propios:** proceso, espacio de direcciones, VMA,
   fichero abierto, inodo. El cerrojo grande pasa a ser la excepción documentada.
2. **Descriptor → fichero abierto (`Arc`) → inodo**, como objeto con su posición y sus flags.
3. **Cerrojo por VMA / tabla de hojas** en lugar de uno por espacio (hoy, 7 044 reintentos
   `pte_ocupado` en 20 000 fallos con dos hilos).
4. **Lectura sin cerrojo con reclamación por épocas** para VFS, rutas y la tabla de procesos.
   La memoria liberada se reutiliza tras un periodo de gracia, no tras esperar acuses.
5. **`syscall/` dividido**: `linux/` (traducción), `portix/` (ABI nativa) y el núcleo común por subsistema.

## Lo que NO se copia de Linux

RCU tal cual es complejo. Se propone reclamación por épocas, más simple y suficiente
con pocas CPU. Hay que medirlo.

## Preguntas para el usuario

1. Lo ya hecho en la 2.2.0 sin cerrojo grande (getpid, reloj, stat/open/read/close en procesos
   sin hilos, fallos de página, COW, munmap con un shootdown): ¿se mantiene hasta que lo
   sustituya este diseño, o se revierte a la vía con cerrojo para simplificar?
2. ¿Épocas propias, o RCU completo?

## Criterio de aceptación

`read`, `write`, `stat`, `open` y los fallos de página no toman el cerrojo grande **por
diseño** (sin intentos que abortan); fuzzer y suite en verde; escalado medido con KVM.
