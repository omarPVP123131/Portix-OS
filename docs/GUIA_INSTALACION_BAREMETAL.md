# Arranque en hardware real (bare-metal) — Portix OS 2.0.0

> **Versión:** Portix OS 2.0.0 «Chronos» · **Arquitectura:** x86_64 únicamente
> **Revisada:** 2026-11-28 contra `scripts/build.py`, `scripts/flash_usb.py` y
> `kernel/src/drivers/`.
>
> **Estado: EXPERIMENTAL, sin verificar.** Toda la certificación de Portix
> (MASTER-PASS 3860/3860, sonda GUI 8/8) se hace en **QEMU**; el hardware real
> no se ha probado en este ciclo (ver [`AUDITORIA_EXTERNA.md`](AUDITORIA_EXTERNA.md)).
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
| RAM | 512 MB | Es la configuración de QEMU con la que se certifica. |
| Firmware | BIOS legacy (o UEFI con CSM) | La imagen de disco con bash es BIOS. La ruta UEFI existe (`portix-uefi.img`) pero está menos probada. |
| Vídeo | Framebuffer VESA (BIOS) o GOP (UEFI) | No hay drivers de GPU nativos para hardware real. |
| Teclado / ratón | PS/2, o USB con emulación legacy del firmware | |
| USB | Memoria de ≥ 4 GB | La imagen raw ocupa ~2,1 GB (dispersa). **Se borra entera.** |

---

## 2. Qué imagen usar

Todas salen de `python3 scripts/build.py --no-run` en `build/dist/`, o
comprimidas de la página de releases / artefactos de CI (`.img.xz`).

| Imagen | Firmware | Incluye bash/nano | Uso |
|---|---|---|---|
| `portix.img` / `portix-dual.img` | BIOS | Sí | Recomendada. `portix-dual.img` es una copia de `portix.img`. |
| `portix-uefi.img` | UEFI | Sí (misma raíz ext2) | Disco GPT para firmware UEFI. |
| `portix.iso`, `portix-uefi.iso` | BIOS+UEFI / UEFI | **No** | Sólo `boot/` + `efi.img`; arrancan el escritorio sin raíz ext2. |
| `portix-ventoy-sim.img` | BIOS | No | Simulación del arranque desde Ventoy, para pruebas. |

Si descargaste un `.img.xz`, descomprímelo primero (`xz -dk portix-dual.img.xz`)
y comprueba la suma con `sha256sum -c SHA256SUMS`.

---

## 3. Grabar el USB

### Opción A: `scripts/flash_usb.py` (Linux)

```bash
python3 scripts/flash_usb.py --list                              # unidades extraíbles
python3 scripts/flash_usb.py --device /dev/sdX --dry-run         # simulación
sudo python3 scripts/flash_usb.py --device /dev/sdX              # graba build/dist/portix-dual.img
sudo python3 scripts/flash_usb.py -i build/dist/portix-uefi.img -d /dev/sdX
```

Calcula el SHA-512 de la imagen, pide confirmación (salvo `--force`) y graba
con `dd`.

### Opción B: `dd`

```bash
lsblk                                   # identifica el USB; NO te equivoques de disco
sudo dd if=build/dist/portix-dual.img of=/dev/sdX bs=4M conv=fsync status=progress
sync
```

### Opción C: Windows

Rufus o balenaEtcher en modo **DD / imagen** con `portix-dual.img`.

### Ventoy

Ventoy arranca `portix.iso`. La ISO lleva la raíz (bash, nano) y
la carga en RAM al arrancar: funciona, pero lo que escribas se pierde al
apagar. Para un sistema persistente graba la imagen de disco directamente.

---

## 4. Firmware

- **BIOS / CSM:** activa el arranque legacy y elige el USB en el menú de
  arranque (F12, F11, Esc o F8 según el fabricante).
- **UEFI puro:** usa `portix-uefi.img` y **desactiva Secure Boot** (el cargador
  EFI no está firmado).
- Si el teclado USB no responde, activa «USB Legacy Support» / «Port 60/64
  emulation».

---

## 5. Qué esperar al arrancar

1. Stage 1/2 cargan el núcleo; se ve el log de arranque y luego el escritorio.
2. En la VM de referencia el escritorio está listo en ~45 s.
3. **Ctrl+Alt+T** o el icono **Bash** abren GNU bash 5.2 a pantalla completa;
   escribe `ayuda` para la guía rápida. Detalles en
   [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md).

Portix **no se instala** en el disco interno: se ejecuta desde el USB. No hay
instalador ni gestor de dual-boot; no toques el disco del equipo.

---

## 6. Diagnóstico

| Síntoma | Causa probable |
|---|---|
| El firmware no ve el USB | Imagen UEFI en modo BIOS o al revés; Secure Boot activo. |
| Pantalla negra tras el cargador | Sin modo VESA/GOP compatible. Prueba la otra ruta de firmware. |
| Teclado o ratón muertos | Sin emulación PS/2 del firmware; el driver xHCI sólo se ha probado en QEMU. |
| Sin red | El único driver de red cableada es Intel e1000, probado sólo en QEMU. |
| No hay bash (MODO DEGRADADO) | Con la ISO: poca RAM para cargar la raíz (la terminal da el motivo; hacen falta 512 MB o más). Con disco: mira `[EXT2]` en el log serie. |

**Consola serie:** el núcleo escribe su log en **COM1 a 38400 8N1**. Con un
cable serie o un adaptador USB-serie:

```bash
screen /dev/ttyUSB0 38400
```

Si lo pruebas en hardware real, abre un issue con el modelo del equipo y el
log serie: es la información que falta para quitar la etiqueta experimental.
