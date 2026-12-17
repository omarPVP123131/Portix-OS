# T-185 · salida ANTES

Árbol de `a4836ec` (T-181) con las pruebas nuevas en `test_posix`. `scripts/headless_runner.py --solo
posix` en QEMU sin KVM, 2026-12-12. El LFB VBE de QEMU es de 1024x768x24.

## Lo que había

El dispositivo DRM (`/dev/dri/card0`, [`kernel/src/drivers/gpu/drm_device.rs`](../../../kernel/src/drivers/gpu/drm_device.rs)
y `sys_drm_ioctl` en `kernel/src/syscall/mod.rs`) no tenía ninguna prueba que contara. Solo lo
ejercitaba la sonda gráfica semanal (`sonda-gui.yml`), que no entra en la suite. En `test_posix`
había tres líneas sin prueba:

```
[TEST 4052] PENDIENTE: Direct Rendering Manager Device Node /dev/dri/card0 (prueba tautologica retirada; pendiente de comprobacion real)
[TEST 4053] SIN-SUSTRATO (T-125): DRM IOCTL Interface & Driver Version Handshake (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)
[TEST 4054] SIN-SUSTRATO (T-125): KMS Plane & Framebuffer Scanout Format XR24 (sin hardware/subsistema real en Portix: no verificable, fase marcada no completada)
```

4053 y 4054 estaban mal clasificadas: el ioctl de versión y `ADDFB2` en XRGB8888 existen. Con la
regla de T-154, una `SIN-SUSTRATO` cuyo subsistema existe tiene que contar.

## Que cada prueba falla si se rompe lo que mide

T-185 no corrige un defecto: añade pruebas. No hay un «antes» en el que fallen por un fallo real, así
que el «antes» es un núcleo con **siete fallos deliberados**, uno por prueba
([`mutaciones.patch`](mutaciones.patch), que se aplica con `git apply` y no entra en el código):

| Prueba | Fallo deliberado |
|---|---|
| 4052 | `open` con `O_CLOEXEC` no marca el fd (`FD_CLOEXEC` = 0) |
| 4053 | `drm_cadena` vuelve a reservar el byte del NUL que truncaba `portix-vbe` en `portix-vb` (el defecto que corrigió el comentario de `drm_cadena`) |
| 4054 | `ADDFB2` acepta cualquier formato de píxel |
| 4989 | `GETRESOURCES` dice que hay dos CRTC |
| 4990 | `DESTROY_DUMB` destruye el objeto aunque lo use un framebuffer (sin `EBUSY`) |
| 4991 | `RMFB` del framebuffer en pantalla no apaga el CRTC |
| 4992 | el evento de un `PAGE_FLIP` llega a todas las aperturas, no solo a la suya |

## Salida con los fallos deliberados

```
[TEST 4052] FAIL: fd=6 FD_CLOEXEC=0 F_GETFL=0x802; fd2=9 FD_CLOEXEC=0 F_GETFL=0x2; card1=-2; close=0/0/-9
[TEST 4053] FAIL: v1.0.0 nombre="?" fecha="?" desc="?" centinelas=true
[TEST 4054] FAIL: AR24=0 dos_planos=-22 XR24=0 fb=2 GETFB=0 (64x32 pitch=256 bpp=32 depth=24 handle=true) tras RMFB=-2 DESTROY=0
[TEST 4989] FAIL: crtcs=2 conectores=1 encoders=1 ids=1/1/1; min/max 1024x768..1024x768; conector conexion=1 modos=1 encoder=1 tipo=15; modo 1024x768@60 "1024x768"; encoder crtc=1 possible=0x1; GETCRTC=0 valido=1 1024x768; conector2=-2 crtc2=-2
[TEST 4990] FAIL: bpp24=-22 ancho0=-22 create handle=2 pitch=400 size=20480; MAP=0 ceros=true conserva=true privado=-22; ADDFB=0 DESTROY(con fb)=0 RMFB=0 DESTROY=-2 otra vez=-2 MAP=-2 mmap=-2
[TEST 4991] FAIL: 1024x768 fb=4 SETCRTC=0 GETCRTC.fb=4; modo+16=-22 fb64x64=-22 fb_inexistente=-2 conector2=-2 GETCRTC.fb=4; RMFB=0 GETCRTC.fb=4 DESTROY=0
[TEST 4992] FAIL: flip=0 B: poll=1 read=32; A: poll=1 revents=0x1 read16=0 read=32 evento tipo=2 long=32 user_data=0x11850000c0ffee01 seq=1 crtc=1; vacio=-11; dup flip=0 read=32 user_data=0x11850000c0ffee02 seq=2; B otra vez=32; flip sin evento=0 read=-11; flags malos=-22
  TOTAL: 2471 | PASSED: 2462 | FAILED: 9
  desglose -> PENDIENTE: 1399, RESUMEN-DE-EPOCA: 219, SIN-SUSTRATO: 574
```

Cada una falla por lo suyo: `FD_CLOEXEC=0`; las tres cadenas cortadas un byte (el centinela queda
dentro y no son UTF-8); `AR24=0`; `crtcs=2`; `DESTROY(con fb)=0`; `GETCRTC.fb=4` tras `RMFB`; `B: poll=1
read=32`. Los otros dos fallos son los de siempre con `--solo` (T-001 y L2b).
