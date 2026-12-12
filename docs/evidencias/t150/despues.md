# T-150 · estado DESPUÉS de la revisión

## La comprobación

Con T-150 «Hecho» y las 14 cabeceras vigentes citando `99a44b4` (`STORAGE.md` está ahora en
`docs/historico/`), `python3 scripts/verificar_semantica.py` sale con código 0:

```
[PASS] Documentos vigentes coherentes con el plan (tickets, RFC, estados y documentos citados)
```

Ningún documento vigente dice ya «Revisado: pendiente (T-150)». Pasan también
`scripts/verificar_estado.py`, `scripts/tablero.py --json`, `scripts/verificar_enlaces.py` y
`scripts/check_repo.py`.

## Qué cambió en cada documento

| Documento | Cambio |
|---|---|
| `CONTRIBUTING.md` | convención real de commits («T-NNN: … [suite completa]», commits de registro, «Plan: …», «CI: …») con ejemplos de la historia; `-serial stdio` sólo con `--display=headless`; tabla de primeros pasos al día |
| `QUICKSTART.md` | `zstd` y e2fsprogs en la lista de apt; un solo `portix.img` BIOS+UEFI |
| `PREREQUISITES.md` | sólo Debian/Ubuntu marcado como probado (la CI); el resto «sin probar (T-192)», sin «Probado en»; e2fsprogs, `zstd` y `rust-src` de nightly en cada bloque; base de 25 paquetes; «Verificación rápida» reescrita |
| `docs/BUILD.md` | igual que `PREREQUISITES.md` en plataformas y dependencias (filas de e2fsprogs, `zstd`, OpenSSL; `xorriso`); pasos 1 y 6 del flujo corregidos |
| `docs/BASH_Y_TERMINAL.md` | §3 con los 25 paquetes de la base (15,6 MB de `.deb`, unos 61 MiB instalados, medido en `99a44b4`); el `ls` de bash es el de GNU; los tiempos de `pkg` se marcan como de la sesión original |
| `docs/BOOT.md` | bootinfo en `0xE00000`, tamaño `0x1B00`, tabla de campos completa (capacidades, `memory_map_generation`, triples de desplazamientos, mapa en `0x100`, reservas, firmware, módulos en `0x1A80`); E820 en `0x5100`; tablas identidad de 8 GB en UEFI; los cinco modos VESA; ISO de 54 MB |
| `docs/GRAPHICS.md` | punteros heredados en `0x5004+`; backbuffer físico `0x5000000`; `PORTIX_BG` `#0F1E30`; el escritorio fija 1024×768 (T-194) |
| `docs/ESCRITORIO.md` | `verification.rs` ya usa el diseño nuevo; los 15 pasos de `PASOS_UI` |
| `docs/PORTIX_SDK_GUIDE.md` | `KernelMessage`: pids de origen y destino, tipo y 40 bytes de datos |
| `docs/LINEA_BASE.md` | notas «Arreglado» en los puntos 2, 3 y 4 de «Lo que señala» y seis filas nuevas en «Antes y después», tomadas de CHANGELOG [Sin publicar] |
| `docs/GUIA_INSTALACION_BAREMETAL.md` | escritorio listo en unos 40 s, como `QUICKSTART.md` |
| `docs/COMPILACION_GUI_LINUX.md` | sin `pkg install busybox-static`; `compilar.sh` con `/bin/bash` |
| `docs/UI.md`, `docs/METODOLOGIA_DEPURACION.md` | sin errores; sólo la cabecera |
| `docs/STORAGE.md` | archivado en `docs/historico/STORAGE.md` con aviso; fuera de `docs/docs.json`; `docs/MEMORY.md` enlaza a `BOOT.md`; T-193 escribe uno nuevo |

## `compilar.sh` con bash, en QEMU

`userland/linux-gui/compilar.sh` pasa de `#!/bin/busybox sh` y `/bin/busybox mkdir|head|wc|grep`
a `#!/bin/bash` y las órdenes de la base. Imagen de esta rama, QEMU sin KVM, red NAT. Se siguieron
los pasos 1 y 2 de la guía tal cual, sin instalar busybox:

```
[PASS] deb-add SDK C + Wayland + Cairo
[PASS] deb-add SDK GTK4 + D-Bus
  [GUI-BUILD] gcc: x86_64-linux-gnu-gcc-14 (Debian 14.2.0-19) 14.2.0
  [GUI-BUILD] pkg-config: 1.8.1
  [GUI-BUILD] wayland-client: 1.23.1 cairo: 1.18.4 gtk4: 4.18.6
  [GUI-BUILD] wayland-scanner genero xdg-shell-client-protocol.h y xdg-shell-protocol.c
  [GUI-BUILD] compilado /usr/local/bin/portix-wl-studio (37424 bytes)
  [GUI-BUILD] compilado /usr/local/bin/portix-gtk4-studio (23104 bytes)
        [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]
   0x0000000000000001 (NEEDED)             Shared library: [libwayland-client.so.0]
   0x0000000000000001 (NEEDED)             Shared library: [libcairo.so.2]
   0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
        [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]
   0x0000000000000001 (NEEDED)             Shared library: [libgtk-4.so.1]
   0x0000000000000001 (NEEDED)             Shared library: [libgio-2.0.so.0]
   0x0000000000000001 (NEEDED)             Shared library: [libgobject-2.0.so.0]
   0x0000000000000001 (NEEDED)             Shared library: [libglib-2.0.so.0]
   0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
  [GUI-BUILD-OK] ambos binarios ELF64 graficos compilados y enlazados dentro de Portix OS
  PROC: exit PID=359 name='/bin/bash' code=0
[PASS] bash compilar.sh en 19 s
```

El guion sigue siendo sh POSIX (`sh -n` lo acepta), así que las sondas semanales, que lo lanzan con
`busybox sh`, no cambian.

## Tickets nuevos

- **T-192** (P3, RFC-0011): probar en una build completa cada plataforma de `PREREQUISITES.md` o
  retirarla.
- **T-193** (P2, RFC-0011): `STORAGE.md` nuevo, escrito desde el código.
- **T-194** (P3, RFC-0015, producto): el escritorio en modos VESA distintos de 1024×768.

La suite no cambia: sin pruebas nuevas, total 3143.

CI: **3143/3143/0** en la run 48916698895 (`5e8ca00`).
