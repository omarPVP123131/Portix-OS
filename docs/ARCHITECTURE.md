# Portix OS — Arquitectura

**Versión del árbol:** 2.1.1 (2026-12-01)
**Plataforma principal:** x86_64
**Estado:** experimental

Este documento describe la arquitectura actual a alto nivel. La presencia de un módulo no equivale a soporte verificado; los criterios de prueba y los defectos abiertos se mantienen en [`TICKETS.md`](historico/TICKETS.md).

## 1. Componentes principales

| Componente | Ubicación | Responsabilidad |
|---|---|---|
| BIOS boot + stage 2 | `boot/boot.asm`, `boot/stage2.asm` | Cargar el kernel y preparar modo largo |
| Cargador UEFI | `boot/efi/` | Leer el kernel, obtener framebuffer/mapa de memoria y construir `PortixBootInfo` |
| Kernel | `kernel/src/` | CPU, memoria, procesos, VFS, red, drivers y syscalls |
| Runtime Ring 3 | `userland/crates/portix-rt/` | Entrada de procesos, allocator y acceso a syscalls |
| Userland | `userland/bin/` | Utilidades y servicios de usuario |
| Build y pruebas | `scripts/` | Construcción, imágenes, QEMU, sondas y validación |

El kernel no declara crates externas en `kernel/Cargo.toml`. El ensamblador se concentra en arranque, interrupciones, cambio de contexto y trampolines de CPU.

## 2. Modelo de arquitectura

Portix es un sistema **híbrido**:

- Los programas y algunos servicios se ejecutan en Ring 3.
- El kernel contiene controladores, VFS, memoria, red y otros subsistemas en Ring 0.
- Existen IPC y mecanismos de aislamiento, pero no todos los drivers son procesos independientes reiniciables.

Por ello no debe describirse como un microkernel puro. Mover drivers a Ring 3 requiere pruebas específicas de aislamiento y recuperación, no únicamente cambiar su ubicación.

## 3. Arranque y mitad superior

### Carga física

Los cargadores depositan la imagen del kernel en la dirección física `0x200000`. El enlazador la coloca virtualmente en:

```text
KERNEL_VMA_OFFSET = 0xFFFFFFFF80000000
Kernel virtual    = 0xFFFFFFFF80200000
```

La definición está en [`kernel/linker.ld`](../kernel/linker.ld) y debe coincidir con `mem::paging::KERNEL_VMA_OFFSET`.

### Trampolín `_start`

Antes de ejecutar Rust, el código de `_start` en `kernel/src/main.rs`:

1. Deshabilita interrupciones y conserva el puntero a `PortixBootInfo`.
2. Limpia `.bss`.
3. Construye un mapa alto de 1 GiB físico mediante páginas de 2 MiB.
4. Instala las entradas de `HH_PDPT` y `PML4[511]` sin sobrescribir una entrada ocupada.
5. Recarga CR3 y salta a la dirección virtual alta.
6. Establece la pila alta y llama a `rust_main`.

`verificar_mitad_superior()` comprueba RIP/RSP altos y la traducción de símbolos. Un mapa incoherente produce `[HH-FALLO]` y detiene la CPU.

### Inicialización Rust

El orden general incluye:

1. Serie y validación de `PortixBootInfo`.
2. Características de CPU, GDT/TSS/IDT y estado por CPU.
3. Marcos físicos, buddy allocator y paginación.
4. Procesos, IPC, módulos y temporizadores.
5. Enumeración PCI y controladores.
6. SMP y módulos experimentales.
7. Framebuffer, entrada, terminal, VFS y red.
8. Carga de `/bin/init` desde la raíz ext2.

Las inicializaciones experimentales no deben interpretarse como certificación de sus respectivas funciones.

## 4. Memoria y paginación

### Mapa y allocator

- Paginación de cuatro niveles: PML4, PDPT, PD y PT.
- El montículo ocupa físicamente 16–80 MiB y se accede mediante su alias alto.
- El buddy allocator cubre 64 MiB, con órdenes definidos en `kernel/src/mem/mod.rs`.
- Los marcos de usuario se obtienen del mapa de memoria del firmware, no simplemente del montículo.
- El back buffer del compositor tiene una reserva física propia.

### Protecciones

- `PRESENT`, `WRITABLE`, `USER` y páginas grandes según el nivel.
- NX solo se escribe cuando EFER.NXE está disponible y activado.
- COW usa un bit disponible para software y conteo de referencias de marcos.
- Los mapeos perezosos se materializan en fallos de página.
- `rango_usuario_permitido()` impide que procesos se superpongan con zonas reservadas del kernel.
- Las tablas de página se comparten con el espacio de usuario solo según las necesidades de syscalls e interrupciones.

La antigua afirmación de que “no hay gestión propia de tablas de páginas” quedó obsoleta: el sistema actual sí construye y mantiene paginación y espacios de direcciones.

## 5. Procesos, hilos y CPU

`kernel/src/process/` contiene la tabla de procesos, creación, `fork`, `execve`, espera, señales y estado de descriptores.

Los hilos comparten espacio de direcciones cuando se solicitan los flags correspondientes y conservan estado específico como TLS, TID y pila. Los futexes proporcionan espera y despertar; su comportamiento se prueba con programas de usuario, no solo con contadores internos.

### SMP

`kernel/src/arch/smp.rs` y `percpu.rs` implementan:

- Descubrimiento ACPI/MADT de CPUs.
- INIT-SIPI-SIPI y trampolín de AP.
- GDT/IDT/LAPIC y estado por CPU.
- IPI para pruebas, replanificación y mantenimiento TLB.
- Planificación y afinidad en escenarios documentados.

Que dos o más CPUs aparezcan en línea no demuestra ausencia general de carreras. Los tickets de memoria, señales y TLB siguen siendo parte de la validación.

## 6. Dos ABI de syscalls

Portix tiene dos puertas diferenciadas:

| Entrada | Consumidor | Despachador |
|---|---|---|
| `int 0x80` | Userland nativo Portix | ABI nativa |
| `syscall` | Binarios Linux x86_64 | Traductor Linux |

Los números pueden coincidir y significar llamadas distintas. La capa Linux no debe delegar arbitrariamente en la nativa. Si no existe traducción explícita, devuelve `ENOSYS`.

El inventario generado en [`ABI_SYSCALLS.md`](ABI_SYSCALLS.md) registra actualmente **156 traducciones Linux explícitas**. No se utiliza el número de constantes nativas como medida de compatibilidad Linux.

## 7. Almacenamiento y VFS

La VFS define operaciones comunes y adaptadores para:

- **ext2:** raíz de lectura/escritura.
- **FAT32:** arranque y datos, con límites indicados por cada adaptador.
- **ramfs:** `/tmp` y `/dev/shm`.
- **procfs:** información del kernel y procesos.

La build genera una raíz ext2 con `mke2fs` y puede comprobarla con `e2fsck`/`debugfs`. Estas herramientas externas son especialmente útiles porque no dependen del VFS de Portix para validar el resultado.

## 8. Red y dispositivos

La pila incluye Ethernet, ARP, IPv4/IPv6, ICMP, DHCP, DNS, UDP y TCP en distinto grado de madurez. El driver Intel e1000 se utiliza en las pruebas QEMU.

NVMe, AHCI, xHCI, HDA y otros controladores tienen rutas de inicialización y sondas específicas. “Dispositivo emulado por QEMU” y “dispositivo físico soportado” son afirmaciones distintas.

WireGuard, XDP, Vulkan, virtualización y módulos similares permanecen experimentales hasta que sus pruebas demuestren el camino funcional anunciado.

## 9. Ring 3 y formatos ejecutables

El cargador ELF admite imágenes nativas y casos concretos de ELF Linux, incluyendo intérpretes dinámicos cuando están disponibles. La pila inicial contiene `argc`, `argv`, `envp` y vectores auxiliares necesarios para los cargadores.

La compatibilidad se valida por programa y versión. No se deduce compatibilidad universal a partir del número de syscalls o de un único binario que arranca.

## 10. Seguridad, `unsafe` y errores

Rust protege el código seguro, pero el kernel contiene `unsafe`, ensamblador, MMIO, DMA y punteros de usuario. Las revisiones deben concentrarse en:

- Validación de rangos y cadenas de usuario.
- Propiedad y liberación de marcos.
- Orden entre PTE, TLB y liberación de memoria.
- Invariantes de cerrojos y estado por CPU.
- Valores de retorno y `errno` exactos.
- Ausencia de panics provocables por entradas hostiles.

## 11. Verificación arquitectónica

```bash
# Higiene y pruebas de anfitrión
python3 scripts/check_repo.py

# Compilación e imágenes
python3 scripts/build.py --no-run --no-vm --no-iso

# Integración
python3 scripts/headless_runner.py --img build/dist/portix.img
python3 scripts/recertify.py --no-build
```

Las decisiones históricas sobre mitad superior se conservan en [`MITAD_SUPERIOR.md`](historico/MITAD_SUPERIOR.md). Algunas fases descritas allí como pendientes ya tienen implementación posterior; prevalecen el código y los tickets actuales.
