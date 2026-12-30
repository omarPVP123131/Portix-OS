# Arranque en hardware real (bare-metal)

> **Estado:** vigente · **Depende de:** [RFC-0022](plan/rfc/RFC-0022-hardware-fisico.md) · **Revisado:** `c60afd4`

> **Versión:** vale para la 2.1.1 publicada y para las preversiones 2.2.0 en desarrollo · **Arquitectura:** x86_64 únicamente
> **Revisada:** contra `scripts/build.py`, `scripts/flash_usb.py` y
> `kernel/src/drivers/`; el procedimiento no ha cambiado con las preversiones.
>
> **Estado: EXPERIMENTAL, sin verificar.** Toda la certificación de Portix
> (la suite completa en la CI con KVM; el último total, en el `CHANGELOG.md`) se hace en **QEMU**. El
> hardware físico no se ha probado de forma sistemática: es la etapa F del plan (RFC-0022).
> Grabar un USB es seguro para el equipo si eliges bien el dispositivo, pero
> espera que falte soporte de drivers. La versión anterior de esta guía («v4.0
> Cosmos») prometía MicroVMs, WireGuard, NPU, arranque en 450 ms y dual-boot
> con Starship: nada de eso existe y se ha retirado.

Para uso diario recomendamos una máquina virtual:
[`QUICKSTART.md`](../QUICKSTART.md) (QEMU) o las imágenes `.vdi`/`.vmdk`
(VirtualBox / VMware) de la [release](https://github.com/omarPVP123131/Portix-OS/releases).

---

## 1. Requisitos

| Componente | Mínimo | Notas |
|---|---|---|
| CPU | x86_64 | Se desarrolla con `-cpu max`; CPUs antiguas sin SSE4/AVX pueden fallar con binarios de Debian. |
| RAM | 512 MB | Es la configuración de QEMU con la que se certifica (la ISO arranca desde unos 256 MB). |
| Firmware | BIOS legacy o UEFI (sin Secure Boot) | `portix.img` y `portix.iso` arrancan con los dos. |
| Vídeo | Framebuffer VESA (BIOS) o GOP (UEFI) | No hay drivers de GPU nativos para hardware real. |
| Teclado / ratón | PS/2, o USB con emulación legacy del firmware | |
| USB | Memoria de ≥ 4 GB | La imagen raw ocupa ~2,1 GB (dispersa). **Se borra entera.** |

---

## 2. Qué imagen usar

Todas salen de `python3 scripts/build.py --no-run` en `build/dist/`, o
comprimidas de la página de releases / artefactos de CI (`.img.xz`).

| Imagen | Firmware | Uso |
|---|---|---|
| `portix.img` | BIOS y UEFI | **Recomendada para el USB.** Sistema completo y persistente: la raíz ext2 vive en el propio USB. |
| `portix.iso` | BIOS y UEFI | Sistema vivo (Ventoy, CD, VM): carga la raíz en RAM. Cambios persistentes opcionales en otro disco y `install` para instalar. |
| `portix.vdi` / `portix.vmdk` | BIOS y UEFI | `portix.img` para VirtualBox / VMware. |

Si descargaste un `.img.xz`, descomprímelo primero (`xz -dk portix.img.xz`)
y comprueba la suma con `sha256sum -c SHA256SUMS`.

---

## 3. Grabar el USB

### Opción A: `scripts/flash_usb.py` (Linux)

```bash
python3 scripts/flash_usb.py --list                              # unidades extraíbles
python3 scripts/flash_usb.py --device /dev/sdX --dry-run         # simulación
sudo python3 scripts/flash_usb.py --device /dev/sdX              # graba build/dist/portix.img
sudo python3 scripts/flash_usb.py -i portix.img -d /dev/sdX      # una imagen descargada
```

Calcula el SHA-512 de la imagen, pide confirmación (salvo `--force`) y graba
con `dd`.

### Opción B: `dd`

```bash
lsblk                                   # identifica el USB; NO te equivoques de disco
sudo dd if=build/dist/portix.img of=/dev/sdX bs=4M conv=fsync status=progress
sync
```

### Opción C: Windows

Rufus o balenaEtcher en modo **DD / imagen** con `portix.img`.

### Ventoy

Ventoy arranca `portix.iso`. La ISO lleva la raíz (bash, nano, coreutils) y la
carga en RAM. Para conservar los cambios, conecta otro disco y ejecuta
`persistence` (lista los discos) y `persistence create N confirm` en la
consola del núcleo: **borra ese disco** y desde el siguiente arranque la
ISO guarda en él lo que escribas. Para un sistema persistente sin ISO, graba
`portix.img` directamente.

---

## 4. Firmware

- **BIOS / CSM:** activa el arranque legacy y elige el USB en el menú de
  arranque (F12, F11, Esc o F8 según el fabricante).
- **UEFI:** la misma `portix.img` (o la ISO) arranca desde la partición EFI;
  **desactiva Secure Boot** (el cargador EFI no está firmado).
- Si el teclado USB no responde, activa «USB Legacy Support» / «Port 60/64
  emulation».

---

## 5. Qué esperar al arrancar

1. Stage 1/2 cargan el núcleo; se ve el log de arranque en la consola de texto
   del núcleo y después `init` abre el escritorio (`portix-wm`).
2. En la VM de referencia (QEMU sin KVM) el escritorio está listo en unos 40 s.
3. **Ctrl+Alt+F2** pasa a la consola de texto (prompt `root@portix:`) y
   **Ctrl+Alt+F1** vuelve al escritorio. En la consola, **Ctrl+Alt+T** abre GNU
   bash 5.2 a pantalla completa y `portix-help` da la lista de órdenes. Detalles en
   [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md).

### Instalar en un disco

Desde la ISO (o desde `portix.img`), la orden `install` de la consola del
núcleo instala Portix en otro disco ATA/IDE o SATA:

```text
install                  # lista los discos
install 1 confirm        # BORRA el disco 1 y escribe Portix (BIOS + UEFI)
install 1 confirm fresco # igual, pero borrando también el /home anterior
```

Si el disco ya tenía una instalación de Portix, su `/home` se conserva: se
guarda antes de copiar y se restaura al terminar, sin pisar lo que la raíz
actual ya tenga en `/home`. Si no se puede guardar (por ejemplo, un `/home`
enorme para la raíz en uso), `install` aborta antes de escribir nada en el
disco; `fresco` es la forma expresa de no conservarlo.

En el escritorio `portix-wm`, el menú de inicio tiene **«Instalar en un disco»**:
un asistente que lista los discos, pide el número y que escribas `confirm`, e
instala mientras el escritorio sigue respondiendo. **«Consola de recuperación»**
abre `recovery`, donde se escriben las mismas órdenes (`install`,
`persistence`, `dmesg`, `debug`; `help` las lista). Las dos usan
`/dev/recovery` y son solo para root.

Copia el área de arranque, la ESP y la raíz viva (con tus cambios). No hay
gestor de dual-boot: **el disco entero se borra** (salvo el `/home` de una
instalación anterior, que se conserva salvo con `fresco`). Mientras copia, no guardes
ficheros: lo que se escriba en la raíz durante la copia puede no llegar al disco. No la uses sobre el disco
interno de un equipo con datos. Se ha probado en QEMU (IDE); en hardware real
no.

---

## 6. Diagnóstico

| Síntoma | Causa probable |
|---|---|
| El firmware no ve el USB | Imagen UEFI en modo BIOS o al revés; Secure Boot activo. |
| Pantalla negra tras el cargador | Sin modo VESA/GOP compatible. Prueba la otra ruta de firmware. |
| Teclado o ratón muertos | Sin emulación PS/2 del firmware; el driver xHCI sólo se ha probado en QEMU. |
| Sin red | Drivers de red cableada: Intel e1000, AMD PCnet y virtio-net, probados sólo en QEMU. El arranque dice qué tarjetas ve (`[NET-NO-CARD]`). |
| No hay bash (MODO DEGRADADO) | Con la ISO: poca RAM para cargar la raíz (la terminal da el motivo). Con disco: mira `[EXT2]` en `dmesg -g ext2` o en el log serie. |

**Consola serie:** el núcleo escribe su log en **COM1 a 115200 8N1**. Con un
cable serie o un adaptador USB-serie:

```bash
screen /dev/ttyUSB0 115200
```

Sin cable serie, el mismo registro está en la consola del núcleo (`dmesg`,
`dmesg -g error`) y, una vez arrancado, en `/var/log/dmesg`. `debug on`
añade trazas detalladas.

Si lo pruebas en hardware real, abre un issue con el modelo del equipo y el
log serie: es la información que falta para quitar la etiqueta experimental.
