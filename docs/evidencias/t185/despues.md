# T-185 · salida DESPUÉS

El mismo árbol que en [`antes.md`](antes.md), con el núcleo sin los fallos deliberados.
`headless_runner.py --solo posix` en QEMU sin KVM, 2026-11-28.
Resumen: TOTAL: 2471 | PASSED: 2469 | FAILED: 2. Los dos fallos (T-001 y L2b) son los de siempre con
`--solo`: comprobaciones del cierre que leen ficheros de secciones que no se ejecutan.

CI: **3152/3152/0** en la run 49019176603 (`4b380b5`).

## El cambio

Solo pruebas: el núcleo no cambia. Siete pruebas de `test_posix` que cuentan, todas sobre
`/dev/dri/card0`, con las estructuras de `drm.h`/`drm_mode.h` comprobadas en tamaño al compilar:

| Prueba | Qué mide |
|---|---|
| 4052 (era `PENDIENTE`) | `open` con `O_CLOEXEC` y `O_NONBLOCK` (`F_GETFD`, `F_GETFL`), una segunda apertura con sus propias banderas, `card1` → `ENOENT`, `close` doble → `EBADF` |
| 4053 (era `SIN-SUSTRATO`, T-125) | `DRM_IOCTL_VERSION` en dos pasadas, como libdrm: longitudes y luego cadenas, con un byte centinela detrás de cada una |
| 4054 (era `SIN-SUSTRATO`, T-125) | `ADDFB2`: XRGB8888 lineal de un plano sí; ARGB8888 y dos planos, `EINVAL`; `GETFB` y, tras `RMFB`, `ENOENT` |
| 4989 | `MODE_GETRESOURCES` en dos pasadas: un CRTC, un conector y un encoder, todos con id 1, y el tamaño de la pantalla; `GETCONNECTOR` conectado con un modo; `GETENCODER` unido al CRTC 1; `GETCRTC`; ids 2 → `ENOENT` |
| 4990 | *dumb buffer*: `CREATE` (24 bpp y ancho 0 → `EINVAL`), `MAP_DUMB`, `mmap` compartido que empieza a cero y conserva lo escrito entre dos mapeos, `MAP_PRIVATE` → `EINVAL`, `DESTROY` → `EBUSY` mientras lo usa un framebuffer, y `ENOENT` en `DESTROY`, `MAP_DUMB` y `mmap` después |
| 4991 | `SETCRTC` con un *dumb buffer* de 1024x768: `GETCRTC` da su framebuffer; otro tamaño de modo, un framebuffer de 64x64, uno inexistente y el conector 2 dan error y no lo cambian; `RMFB` lo apaga (`fb_id` 0) |
| 4992 | `PAGE_FLIP` con `DRM_MODE_PAGE_FLIP_EVENT` en la apertura A: `DRM_EVENT_FLIP_COMPLETE` (tipo 2, 32 bytes, su `user_data`, CRTC 1) solo en A; `poll` y `read` de B no ven nada (`EAGAIN`); un búfer de 16 bytes no consume el evento; un `dup` de A comparte la cola; un flip sin el indicador no encola nada; la secuencia avanza uno por flip; banderas desconocidas → `EINVAL` |

Las pruebas dejan el dispositivo como lo encontraron: cada objeto y framebuffer que crean se
destruye, también si fallan a medias.

4053 y 4054 dejan `SIN-SUSTRATO` (T-125 pasa de 17 a 15) y 4052 deja `PENDIENTE`: fuera del cómputo
quedan PENDIENTE 1399, SIN-SUSTRATO 574 y RESUMEN-DE-EPOCA 219.

## Salida

```
[TEST 4052] /dev/dri/card0 se abre con O_CLOEXEC y O_NONBLOCK, cada open es una apertura propia y card1 da ENOENT (fd=6 FD_CLOEXEC=1 F_GETFL=0x802; fd2=9 FD_CLOEXEC=0 F_GETFL=0x2; card1=-2; close=0/0/-9)
[TEST 4053] DRM_IOCTL_VERSION en dos pasadas, como libdrm, sin pasarse de la capacidad (v1.0.0 nombre="portix-vbe" fecha="20261105" desc="Portix firmware framebuffer dumb KMS" centinelas=true)
[TEST 4054] ADDFB2 acepta XRGB8888 lineal de un plano y rechaza ARGB8888 y dos planos; GETFB devuelve lo registrado (AR24=-22 dos_planos=-22 XR24=0 fb=1 GETFB=0 (64x32 pitch=256 bpp=32 depth=24 handle=true) tras RMFB=-2 DESTROY=0)
[TEST 4989] MODE_GETRESOURCES da un CRTC, un conector y un encoder; el conector esta conectado con el modo de la pantalla (crtcs=1 conectores=1 encoders=1 ids=1/1/1; min/max 1024x768..1024x768; conector conexion=1 modos=1 encoder=1 tipo=15; modo 1024x768@60 "1024x768"; encoder crtc=1 possible=0x1; GETCRTC=0 valido=1 1024x768; conector2=-2 crtc2=-2)
[TEST 4990] dumb buffer: CREATE, MAP_DUMB y mmap compartido a cero que conserva lo escrito, DESTROY con EBUSY mientras lo usa un framebuffer (bpp24=-22 ancho0=-22 create handle=2 pitch=400 size=20480; MAP=0 ceros=true conserva=true privado=-22; ADDFB=0 DESTROY(con fb)=-16 RMFB=0 DESTROY=0 otra vez=-2 MAP=-2 mmap=-2)
[TEST 4991] SETCRTC con un dumb buffer de la pantalla: GETCRTC lo da, los malos no lo cambian y RMFB lo apaga (1024x768 fb=3 SETCRTC=0 GETCRTC.fb=3; modo+16=-22 fb64x64=-22 fb_inexistente=-2 conector2=-2 GETCRTC.fb=3; RMFB=0 GETCRTC.fb=0 DESTROY=0)
[TEST 4992] PAGE_FLIP con evento: el DRM_EVENT_FLIP_COMPLETE llega solo a su apertura, el dup la comparte y la secuencia avanza (flip=0 B: poll=0 read=-11; A: poll=1 revents=0x1 read16=0 read=32 evento tipo=2 long=32 user_data=0x11850000c0ffee01 seq=1 crtc=1; vacio=-11; dup flip=0 read=32 user_data=0x11850000c0ffee02 seq=2; B otra vez=-11; flip sin evento=0 read=-11; flags malos=-22)
  TOTAL: 2471 | PASSED: 2469 | FAILED: 2
  desglose -> PENDIENTE: 1399, RESUMEN-DE-EPOCA: 219, SIN-SUSTRATO: 574
```

En el serie del núcleo, las dos copias reales al LFB:

```
[DRM] SETCRTC shadow->LFB fb=3 mode=1024x768
[DRM] SETCRTC shadow->LFB fb=5 mode=1024x768
[DRM] PAGE_FLIP copia software completada fb=5
```
