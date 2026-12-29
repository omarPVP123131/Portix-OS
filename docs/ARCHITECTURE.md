# Portix OS — Arquitectura

> **Estado:** vigente · **Depende de:** [RFC-0002](plan/rfc/RFC-0002-identidad-y-promesa.md), [RFC-0012](plan/rfc/RFC-0012-modelo-dos-abis.md), [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md) · **Revisado:** `c60afd4`

Describe la arquitectura de hoy a alto nivel, en x86_64 (la única plataforma). Que exista un módulo
no quiere decir que funcione: lo que falta y en qué orden está en el
[plan maestro](plan/PLAN_MAESTRO.md) y sus [tickets](plan/TICKETS.md); la versión vigente, en
[`estado.json`](estado.json).

## 1. Componentes principales

| Componente | Ubicación | Responsabilidad |
|---|---|---|
| BIOS boot + stage 2 | `boot/boot.asm`, `boot/stage2.asm` | Cargar el kernel y preparar modo largo |
| Cargador UEFI | `boot/efi/` | Leer el kernel, obtener framebuffer/mapa de memoria y construir `PortixBootInfo` |
| Kernel | `kernel/src/` | CPU, memoria, procesos, VFS, red, drivers y syscalls |
| Runtime Ring 3 | `userland/crates/portix-rt/` | Entrada de procesos, allocator y acceso a syscalls |
| Userland | `userland/bin/` | Utilidades y servicios de usuario |
| Build y pruebas | `scripts/` | Construcción, imágenes, QEMU, sondas y validación |

El núcleo no declara crates externas en `kernel/Cargo.toml` (regla 1 de RFC-0024). El ensamblador se concentra en arranque, interrupciones, cambio de contexto y trampolines de CPU.

## 2. Modelo de arquitectura

Portix es un sistema **híbrido**:

- Los programas y algunos servicios se ejecutan en Ring 3.
- El kernel contiene controladores, VFS, memoria, red y otros subsistemas en Ring 0.
- Existen IPC y mecanismos de aislamiento, pero no todos los drivers son procesos independientes reiniciables.

Por ello no debe describirse como un microkernel puro. El destino lo decide RFC-0002 (arquitectura híbrida): memoria, procesos, VFS y planificador se quedan en el núcleo; los drivers, los servicios de riesgo y el escritorio pasan a Ring 3 y se pueden reiniciar (etapa E, RFC-0021 y RFC-0023). Mover un driver exige pruebas de aislamiento y de recuperación, no solo cambiarlo de sitio.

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

`verify_upper_half()` comprueba RIP/RSP altos y la traducción de símbolos. Un mapa incoherente produce `[HH-FAILURE]` y detiene la CPU.

### Inicialización Rust

El orden general incluye:

1. Serie y validación de `PortixBootInfo`.
2. Características de CPU, GDT/TSS/IDT y estado por CPU.
3. Marcos físicos, buddy allocator y paginación.
4. Procesos, IPC, módulos y temporizadores.
5. Enumeración PCI y controladores.
6. SMP y módulos experimentales.
7. Framebuffer, entrada, terminal, VFS y red.
8. Carga de `/bin/init` desde la raíz ext2. Corre como pid 1 de verdad (T-166): adopta a los huérfanos y los recoge con `waitpid`.

Las inicializaciones experimentales no deben interpretarse como certificación de sus respectivas funciones.

## 4. Memoria y paginación

### Mapa y allocator

- Paginación de cuatro niveles: PML4, PDPT, PD y PT.
- El montículo ocupa físicamente 16–80 MiB y se accede mediante su alias alto.
- El asignador *buddy* cubre esos 64 MiB, con órdenes definidos en `kernel/src/mem/mod.rs`.
- Los marcos de usuario se obtienen del mapa de memoria del firmware, no simplemente del montículo.
- El back buffer del compositor tiene una reserva física propia.

### Protecciones

- `PRESENT`, `WRITABLE`, `USER` y páginas grandes según el nivel.
- NX solo se escribe cuando EFER.NXE está disponible y activado.
- COW usa un bit disponible para software y conteo de referencias de marcos.
- Los mapeos perezosos se materializan en fallos de página.
- `rango_usuario_permitido()` impide que procesos se superpongan con zonas reservadas del kernel.
- Cada proceso tiene su espacio de direcciones; el núcleo está mapeado en la mitad superior de todos.

El detalle (mapa físico, montículo, marcos de usuario, TLB) está en [`MEMORY.md`](MEMORY.md).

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

Los números pueden coincidir y significar llamadas distintas. La capa Linux no delega en la nativa: si no hay traducción explícita, devuelve `ENOSYS`. El modelo lo fija RFC-0012; desde la etapa A cada proceso queda atado a su ABI al hacer `execve` (RFC-0005).

El inventario de traducciones explícitas se genera del código en [`ABI_SYSCALLS.md`](ABI_SYSCALLS.md). El número de constantes nativas no mide la compatibilidad con Linux.

## 7. Almacenamiento y VFS

La VFS define operaciones comunes y adaptadores. Los que prueba la suite:

- **ext2:** raíz de lectura/escritura.
- **FAT32:** la partición de arranque, montada en `/boot` de solo lectura.
- **ramfs:** `/tmp` y `/dev/shm`.
- **procfs** y **devfs:** información del núcleo y de los procesos, y dispositivos.

No hay ext4, ISO 9660 ni tmpfs propios: `mount -t tmpfs` monta un ramfs. Los ficheros `ext4.rs`, `iso9660.rs` y `tmpfs.rs` que había en `kernel/src/drivers/storage/` no los llamaba nadie y se retiraron con T-151 ([inventario](evidencias/t151/inventario.md)).

La build genera una raíz ext2 con `mke2fs` y puede comprobarla con `e2fsck`/`debugfs`. Estas herramientas externas son especialmente útiles porque no dependen del VFS de Portix para validar el resultado.

## 8. Red y dispositivos

La pila incluye Ethernet, ARP, IPv4/IPv6, ICMP, DHCP, DNS, UDP y TCP en distinto grado de madurez. El driver Intel e1000 se utiliza en las pruebas QEMU.

Las tarjetas de red con driver son e1000 (la de las pruebas en QEMU), PCnet y virtio-net (VirtualBox). NVMe, AHCI, IDE, xHCI, HDA y otros controladores tienen rutas de inicialización y sondas específicas. «Dispositivo emulado por QEMU» y «dispositivo físico soportado» son afirmaciones distintas (RFC-0022).

T-151 retiró los módulos que se compilaban sin que nadie los llamara (Wi-Fi, cortafuegos, TLS del núcleo, audio multicanal…); `scripts/test_live_modules.py` impide que vuelvan. `/dev/dsp` acepta las muestras y las descarta (el sonido real es T-184). `drivers/gpu/` es solo el DRM de `/dev/dri/card0`, *dumb buffers* sobre el framebuffer del firmware; sus pruebas son T-185.

## 9. Ring 3 y formatos ejecutables

El cargador ELF admite imágenes nativas y casos concretos de ELF Linux, incluyendo intérpretes dinámicos cuando están disponibles. La pila inicial contiene `argc`, `argv`, `envp` y vectores auxiliares necesarios para los cargadores.

La compatibilidad se valida por programa y versión. No se deduce compatibilidad universal a partir del número de syscalls o de un único binario que arranca.

## 10. Seguridad, `unsafe` y errores

La promesa la fija RFC-0002: ningún programa, con o sin privilegios, puede detener el núcleo ni tocar memoria que no sea suya. Hoy no se cumple del todo: la etapa A cerró los agujeros de privilegio en la ABI de Linux (solo root, frontera `strict` por defecto desde T-283; hechos T-056…T-059, T-152, T-153, T-156, T-157, T-253 y T-091), pero el núcleo aún se puede parar desde usuario (RFC-0006, etapa B), faltan las protecciones del procesador (RFC-0007, etapa C) y la concesión por proceso de la ABI nativa (RFC-0004, etapa E).

Rust protege el código seguro, pero el núcleo contiene `unsafe`, ensamblador, MMIO, DMA y punteros de usuario. Las revisiones deben concentrarse en:

- Validación de rangos y cadenas de usuario.
- Propiedad y liberación de marcos.
- Orden entre PTE, TLB y liberación de memoria.
- Invariantes de cerrojos y estado por CPU.
- Valores de retorno y `errno` exactos.
- Ausencia de panics provocables por entradas hostiles.

## 11. Verificación arquitectónica

```bash
# Higiene, plan y pruebas de anfitrión
python3 scripts/check_repo.py

# Compilación e imágenes
python3 scripts/build.py --no-run

# Arranque de las imágenes (BIOS y UEFI) y suite completa
python3 scripts/ci_boot.py
python3 scripts/headless_runner.py --img build/dist/portix.img
# La suite rápida desde la ISO (T-245): la CI la pasa en cada push y la release la exige
python3 scripts/headless_runner.py --iso --quick

# Fuzzer de syscalls (T-225): 5 minutos, informe en build/logs/fuzz-informe.json
python3 scripts/fuzz_syscalls.py --minutes 5
```

El fuzzer corre en la CI (trabajo `fuzz`): 5 minutos con `[full suite]`, en los tags y a mano,
y 60 cada noche. Por ahora informa de las paradas sin bloquear la publicación; exigir cero paradas
es el criterio de T-065 (RFC-0006), al cerrar la etapa B.

La certificación vale cuando la suite completa pasa en la CI con KVM (`[full suite]` en el commit).
La suite rápida desde la ISO (trabajo `iso`) corre siempre y la release la necesita: la ISO de la
alpha.14 a la 16 se publicó rota porque solo se probaba el disco (T-244, T-245). Si el núcleo se
para (una CPU en `cli; hlt` o todas con las interrupciones cerradas, y la serie quieta), el runner
corta la pasada con la última `[EXCEPTION]` y rc 1 en vez de agotar los plazos (T-246).

Las decisiones históricas sobre mitad superior se conservan en [`MITAD_SUPERIOR.md`](historico/MITAD_SUPERIOR.md). Algunas fases descritas allí como pendientes ya tienen implementación posterior; prevalecen el código y los tickets actuales.
