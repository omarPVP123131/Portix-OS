# T-276 · VirtualBox con 3,5 GiB: `#PF` en las tablas ACPI

RFC-0014 (2.2.0: estable y medido). Informe del usuario del 2026-12-20: una captura de VirtualBox con
`SISTEMA DETENIDO`.

## Antes

- **La captura.** `#PF` con `CR2=0x00000000DFFF0030`, `RIP=0xFFFFFFFF80373C2A`, `EC=0` y
  `CR3=0x1000`. La imagen era `portix-ventoy-sim.img.xz`, una variante que desapareció en la 2.1.0. La
  otra captura del mismo informe dice `PORTIX OS v2.0.0 'CHRONOS'`.
- **Qué lee esa dirección.** VirtualBox deja la RSDT en `0xDFFF0000`, al final de la RAM baja de una
  VM de 3,5 GiB. `+0x30` es la cuarta entrada de la RSDT (las entradas empiezan en `+0x24` y miden 4
  bytes). En BIOS el núcleo solo tiene mapeado el primer GiB (mapa directo) y la identidad del stage2.
  Leer la RSDT sin mapearla da `#PF` con el `CR3` de arranque (`0x1000`).
- **Ya corregido en el código.** El commit `a60499f` (2026-11-28 10:25 UTC, «smp: mapear bajo demanda
  las tablas ACPI») mapea cada página ACPI antes de leerla y la quita al terminar. Hoy ese código está
  en `kernel/src/arch/smp/acpi.rs` (`ensure_physical` y `free_acpi_mappings`). La imagen de la captura
  es de antes de la 2.1.0.
- **Nada lo vigilaba.** `scripts/ci_arranque.py` arranca siempre con 1 GiB. Con 1 GiB el firmware
  deja las tablas por debajo de `0x40000000`, dentro del mapa directo, así que el camino que falló
  nunca se ejercitaba.

## Reproducción con la imagen actual

Es la imagen de `62edfd9` en QEMU (TCG), con la memoria de la VM del informe: 3583 MiB, 6 CPU y
PCnet. Con 3583 MiB, SeaBIOS deja las tablas ACPI en `0xDFEExxxx`, donde las deja VirtualBox. El
sandbox tiene 2 GiB, así que la RAM del invitado va en un fichero (`memory-backend-file`). En la CI no
hace falta.

| Firmware | Tablas ACPI | Resultado |
|---|---|---|
| BIOS (SeaBIOS) | `[SMP] tablas ACPI leidas fuera del mapa directo: 1 paginas mapeadas y liberadas`; `RSDP (BIOS) MADT en 0x00000000DFEE2409: 6 LAPIC habilitadas` | 6 de 6 núcleos en línea; `init process PID=1 registered` |
| UEFI (OVMF) | `RSDP (cargador) MADT en 0x00000000DF978000` (el cargador UEFI mapea toda la memoria) | 6 de 6 núcleos; PID 1 |

El asignador de marcos usa 941 MiB de los 3,5 GiB (`0x05300000-0x40000000`). Limitarse al mapa
directo es lo previsto hasta la fase B.3 y no detiene el arranque.

## Cambio

`scripts/ci_arranque.py` gana dos casos, `vbox-bios` y `vbox-uefi`: `portix.img` con 3583 MiB, 6 CPU
y `-nic user,model=pcnet`, en cada push. En BIOS, además de la raíz y PID 1, el caso exige
`[SMP] tablas ACPI leidas fuera del mapa directo: …`. Si falta, el arranque no pasó por el camino que
se quiere vigilar y el caso falla con «PID 1 sin pasar por las tablas ACPI fuera del mapa directo
(T-276)».

## Resultado

Los dos casos pasan en la run [50654515525](https://github.com/omarPVP123131/Portix-OS/actions/runs/50654515525) (`b28fd8f`), al primer
intento. `vbox-bios`: «tablas ACPI leidas fuera del mapa directo: 1 paginas mapeadas y liberadas», MADT
en `0xDFEE2409`, 6 LAPIC, los 5 AP en línea y PID 1. `vbox-uefi`: MADT en `0xDF978000` (tablas del
cargador) y PID 1. La suite completa da 3293/3293/0. T-276 queda hecho.
