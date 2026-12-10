# T-151 — Módulos del núcleo que prometen más de lo que la suite comprueba

Fecha: 2026-11-28. RFC-0014, etapa 0. Commit medido: `102713e`.

Cómo se hizo:

1. Se recorrieron **todos** los `.rs` de `kernel/src` con
   [`escanear.py`](escanear.py), no solo los cinco que nombraba el ticket. Para cada fichero se
   midió cuántos ficheros de fuera lo nombran (`modulo::` o `use … modulo`) y cuántas de sus `pub fn`
   se llaman desde fuera.
2. Los candidatos se leyeron a mano: la cabecera (qué dice), quién los llama (qué hace) y qué pruebas
   de `userland/bin/test_posix`, del runner (`scripts/headless_runner.py`) y de la CI
   (`.github/workflows/`) los tocan.

Las rutas son relativas a `kernel/src/` salvo que se diga otra cosa. «Cuenta» quiere decir que la
prueba entra en las 3126 certificadas. Las pruebas `SIN-SUSTRATO`, `PENDIENTE` y `RESUMEN-DE-EPOCA` no
cuentan (`docs/PRUEBAS_PENDIENTES_TEST_POSIX.md`).

## 1. Código muerto: se compila y nadie lo llama (3313 líneas)

| # | Módulo | Qué dice | Qué hace (medido) | Qué prueba la suite |
|---|---|---|---|---|
| M1 | `drivers/net/wifi_80211.rs` (46) | «Wi-Fi 6E/7 (AX210/BE200, MT7922), WPA3-SAE y Bluetooth 5.4 con LC3» | una estructura con cadenas fijas (`link_speed_mbps: 2400`, `wpa3_sae_active: true`) y `#![allow(dead_code)]`; 0 llamadas de fuera | nada que cuente: 3747, 3749, 4406… son `SIN-SUSTRATO` |
| M2 | `drivers/storage/ext4.rs` (700) | «Ext4 con lectura y escritura completa», extents y diario JBD2 | 0 llamadas de fuera; no está en la tabla de tipos de `mount` (`syscall/mod.rs:16565` solo conoce ext2, FAT, ramfs/tmpfs…) | nada que cuente: 2694, 2724, 2733, 2734, 3346, 3350 son `SIN-SUSTRATO` |
| M3 | `drivers/storage/tmpfs.rs` (252) | «tmpfs dinámico con cuotas (bytes e inodos) y StatVFS» | 0 llamadas de fuera; su autoprueba `run_tmpfs_self_test` (:206) no la llama nadie. `mount -t tmpfs` monta **ramfs** (`syscall/mod.rs:16565`), sin cuotas | 4032 y 4033 (cuotas) son `PENDIENTE`; 4952 cuenta, pero prueba `mount` de ramfs |
| M4 | `drivers/storage/iso9660.rs` (146) | «lector ISO 9660 para CD-ROM (ATAPI)» | 0 llamadas de fuera. El arranque desde ISO no lo usa: el cargador deja la raíz en RAM (`ramdisk.rs`) | 3480 es `SIN-SUSTRATO` |
| M5 | `drivers/storage/ext2.rs` (281) | «Implementación del sistema de archivos Ext2» | 0 llamadas de fuera: la ext2 de verdad es `fs/ext2.rs` (2397 líneas, la raíz). Es una copia antigua de solo lectura | — (la suite prueba `fs/ext2.rs`) |
| M6 | `drivers/storage/cache.rs` (140) | «Page cache / block buffer cache para la VFS» | nadie llama a `cache_read_sector`, `cache_write_sector` ni `cache_invalidate_sector`. La orden `cache` de la terminal del núcleo (`ui/window/terminal_exec.rs:216`) imprime «Page Cache: 0 aciertos, 0 fallos» de una caché que no se usa. La caché real es la de bloques de `fs/ext2.rs` (`cache_bloques`, :2170) | nada |
| M7 | `crypto/` (848: `tls.rs`, `x25519.rs`, `chacha20poly1305.rs`, `sha512.rs`, `mod.rs`) | «pila criptográfica nativa; TLS 1.3 (RFC 8446)» | `run_crypto_self_test` (`crypto/mod.rs:11`) no la llama nadie; ninguna otra parte del núcleo usa el módulo. El TLS que usa `curl` es otro, el de `portix_rt::tls13` en espacio de usuario (`docs/PORTIX_SDK_GUIDE.md:92`) | nada del núcleo (las pruebas TLS que cuentan son del de usuario) |
| M8 | `net/firewall.rs` (108) | «motor de filtrado de paquetes y cortafuegos» | 0 llamadas de fuera: `net/mod.rs` no filtra nada | 3320 y 3322 son `PENDIENTE`, 3321 `SIN-SUSTRATO` |
| M9 | `console/terminal/ansi.rs` (315) | «emulador ANSI/VT100: 256 colores y TrueColor» | `AnsiState`, `AnsiSpan`, `parse_ansi_spans`, `strip_ansi` y su autoprueba: 0 usos de fuera (`#![allow(dead_code)]`). La terminal de `portix-wm` está en espacio de usuario | — |
| M10 | `ui/exception.rs` (27) | «pantalla de error/excepción del núcleo» | `draw_exception`: 0 llamadas; el pánico escribe en la serie y en la consola por otro camino | — |
| M11 | `drivers/audio/multichannel.rs` (250) | «servidor de audio multicanal en Ring 3 con Fast-IPC, zero-copy, 5.1/7.1, downmix ITU-R BS.775 y audio 3D» | vive en el núcleo (no en Ring 3); `multichannel_audio_init` registra un flujo 5.1 al arrancar y nada más lo toca; `get_multichannel_status` no la llama nadie | nada |
| M12 | `drivers/audio/duplex.rs` (122) | «reproducción y captura simultáneas, micrófono, ganancia por aplicación» | `audio_duplex_init` registra dos nombres; `start_mic_capture` y el resto: 0 llamadas | nada |
| M13 | `drivers/storage/file_handle.rs` (78) | un `FileHandle` sobre volúmenes FAT32 | 0 usos de fuera: el `FileHandle` que se usa es otro, el de `syscall/types.rs:31`. Lo encontró la guardia nueva (§4), no la búsqueda a mano | — |

Dentro de ficheros vivos hay también piezas muertas del mismo tipo:

- `drivers/audio/mod.rs:281–393`: el mezclador de tonos `AudioMixer` (`audio_play_ui_click`,
  `audio_play_window_open`, `audio_play_note`…). `mix_samples` no la llama nadie: no suena nada.
- `drivers/audio/hda.rs:559–654`: `AudioMixerServer` (`register_client`, `mix_and_send`). Nadie lo
  usa.
- La comprobación del escritorio (`ui/window/verification.rs`, paso 15) ejecutaba la orden `cache` y
  exigía la línea «Page Cache». El runner la cuenta como «Window Manager: Ext2 Filesystem & Page Cache»
  (`headless_runner.py:2942`). Comprobaba que se imprimen las cifras de M6, siempre 0.

## 2. Vivo, pero promete más de lo que hace

### A1. `/dev/dsp` descarta las muestras y tres pruebas que cuentan dicen lo contrario

- `audio_write` (`drivers/audio/mod.rs:162`) copia los bytes del usuario a un búfer local, suma el
  contador `bytes_streamed` y **los tira**. No llegan al HDA ni a ningún sintetizador, aunque haya un
  controlador HDA presente (el que prueba el ensayo de silicio).
- El arranque anuncia «activado sintetizador de audio virtual PCM en /dev/dsp [OK]» (:145) y
  «Dispositivos /dev/dsp y /dev/snd/pcmC0D0p registrados exitosamente» (:158).
  `/dev/snd/pcmC0D0p` no existe: no está en `DEVFS_ENTRIES` (`drivers/storage/vfs.rs:908`).
- Pruebas que **cuentan** (`headless_runner.py:6213`, `6214`, `6244`):
  - **2692** abre `/dev/dsp` e imprime «verified (44.1kHz 16-bit Stereo)». Solo comprueba el `open`.
  - **2693** escribe 256 bytes e imprime «audio pcm **dma streaming** write verified». Solo comprueba
    que `write` devuelve 256.
  - **2723** imprime «audio hardware **dma streaming** and pcm device verified». Es una
    **tautología**: si el `open` falla, `written` vale 128 por defecto, y si el `write` falla también
    (`unwrap_or(128)`). Pasa aunque `/dev/dsp` no exista.
    (`userland/bin/test_posix/src/main.rs:38069`). T-104 no la vio.

### A2. `drivers/gpu/`: la cabecera promete una pila que no existe

- `drivers/gpu/mod.rs` dice «DRM/KMS, asignador de VRAM TTM/GEM, vallas de sincronización y anillos
  DMA».
- Solo existe `drm_device.rs` (407 líneas). Su propia cabecera es honesta: un CRTC, un conector,
  *dumb buffers* XRGB8888 sobre el framebuffer del firmware y `SETCRTC` con copia.
- Ese dispositivo está vivo: `/dev/dri/card0`, `syscall/mod.rs:2272`, `3543`, `3571`.
- Ninguna prueba que cuenta lo ejercita. 4052, 4053, 4556 y 4616 son `PENDIENTE` o `SIN-SUSTRATO`.
  Solo lo toca la sonda gráfica semanal (`portix_egl_studio`, T-109).

## 3. Lo que sí está cubierto (descartado)

| Módulo | Cobertura medida |
|---|---|
| `storage/nvme.rs`, `storage/ahci.rs`, `bus/xhci.rs`, `audio/hda.rs` (identidad por verbos) | ensayo de silicio en cada ejecución de la suite: `headless_runner.py:599` añade los cuatro controladores a QEMU y `:8569` exige `[SILICIO-PASS]` |
| `net/pcnet.rs`, `net/virtio_net.rs`, `net/e1000.rs` | `scripts/prueba_red.py` en `build.yml:139` (la misma prueba con cada tarjeta, `PORTIX_NIC`) |
| `net/ipv6.rs`, `net/dns.rs`, `net/dhcp.rs`, `net/tcp.rs`, `net/udp.rs` | 45 pruebas de `AF_INET6` y la red de la suite |
| `lkm/` | `init_module`/`finit_module`/`delete_module`, 48 menciones en `test_posix` |
| `storage/gpt.rs`, `atapi.rs`, `ab_slot.rs`, `instalador.rs`, `persistencia.rs`, `ramdisk.rs`, `mkfs.rs` | con llamadas desde el arranque o la consola. Sus cabeceras describen lo que hacen; su cobertura es la de RFC-0016/T-027, no la de este ticket |

## Reproducir

```sh
python3 docs/evidencias/t151/escanear.py
```

Sale la tabla `fichero / líneas / refs / pubfn / usadas` de los ficheros sin referencias de fuera o
con menos de un tercio de sus `pub fn` en uso. Es ruidosa por nombres genéricos (`new`, `open`), así
que cada fila se confirmó a mano. `fs/ramfs_adaptador.rs` sale con 0 referencias, pero se usa por el
rasgo `SistemaDeFicheros`. `ui/window/terminal_exec.rs` se usa desde su propio directorio.

## 4. Decisiones del usuario (2026-11-28) y lo que se hizo

| Grupo | Decisión | Hecho en T-151 |
|---|---|---|
| §1, código muerto | **retirarlo** | se borraron M1–M13, el mezclador de tonos de `audio/mod.rs` (queda solo el volumen de los ioctl) y `AudioMixerServer` de `hda.rs`; la orden `cache` de la terminal del núcleo desaparece. El paso 15 del escritorio solo comprueba `mount` y su chequeo se llama «Window Manager: Ext2 Filesystem Mount». Las pruebas `SIN-SUSTRATO` y `PENDIENTE` siguen igual |
| A1, `/dev/dsp` | **pruebas y mensajes honestos ya y ticket del sonido real** | 2692, 2693 y 2723 dicen lo que comprueban; 2723 falla si `/dev/dsp` no se abre con `O_WRONLY` o no acepta los 128 bytes; el arranque dice «/dev/dsp registrado: acepta las muestras y las descarta (sin salida de sonido, T-184)». Ticket **T-184** (P3) |
| A2, `gpu/` | **corregir la cabecera y abrir un ticket de pruebas** | la cabecera de `drivers/gpu/mod.rs` describe el DRM que existe. Ticket **T-185** (P2) |

La guardia [`scripts/test_modulos_vivos.py`](../../../scripts/test_modulos_vivos.py) corre con las
pruebas unitarias del anfitrión (`check_repo.py`). Comprueba:

- que ningún fichero de `kernel/src` deje de tener quien lo nombre desde fuera, salvo tres que se usan
  por un rasgo o por métodos;
- que la cabecera de `gpu/` no prometa TTM/GEM;
- que lo que imprimen 2692, 2693 y 2723 no diga «DMA» ni «44.1kHz», y que 2723 no tenga el valor por
  defecto que la hacía pasar sola;
- que el arranque no anuncie un sintetizador ni `/dev/snd/pcmC0D0p`.

Antes del cambio falla en sus cinco pruebas; después pasa (`docs/evidencias/t151/antes.md`,
`despues.md`). La cifra de la suite no cambia: **3126**.
