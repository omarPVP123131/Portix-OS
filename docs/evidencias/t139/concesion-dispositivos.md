# T-139 — Concesión explícita de un dispositivo: ni root sin concesión

## Aceptación (TICKETS.md)

- Driver de prueba funciona con la concesión y recibe `EPERM` sin ella, también como root.
- `REG_IRQ` solo para el proceso con la concesión de esa IRQ (hoy root puede desviar teclado y ratón, IRQ 1/12).
- Evidencia en `docs/evidencias/t139/`.

Resultado final: la **concesión explícita** (RFC-0004 opción c) es obligatoria para puertos, MMIO, IRQ y entrada, incluso para root; el núcleo la concede por pid con un acto auditado en la serie (`[GRANT]`/`[REVOKE]`). CI `[full suite]` **cert 3306/3306/0** (run `51674680638`, commit `3e82014`).

## 1. El modelo de la concesión

`DevGrant { kind: u8, base: u64, len: u64 }` con `DEV_GRANT_MAX = 8` por proceso (`kernel/src/process/types.rs`); kinds `0` ports, `1` mmio, `2` irq, `3` input (la entrada es `base = len = 0`).

- `GRANT_DEVICE(pid, kind, base, len)` (syscall `358`) y `REVOKE_DEVICE(pid, kind, base, len)` (`359`): solo root (`-EPERM` si no), pid existente (`-ESRCH` si no), recurso válido (`-EINVAL`: kind > 3, ports `len > 0x1_0000`, mmio `len > 0x100_0000`, irq `base ≥ 16`, pid 0). Duplicado → `0` (idempotente); `REVOKE` devuelve cuántas quitó; sin hueco → `-ENOSPC`.
- La **autoconcesión es un acto explícito y auditado** (decisión del 2026-12-23): root puede concederse a sí mismo por su pid real (el hijo de init se concede MMIO + entrada antes del `execve`, sin carrera).
- `grant_covers`: `g.base <= base && (base - g.base) + len <= g.len`.
- **El fork no hereda** concesiones (cada proceso las recibe por acto propio o de quien lo crea); **el execve las conserva** (el binario concedido sigue siendo el mismo).
- `REG_IRQ` (T-163): solo quien tiene la concesión de esa IRQ, y solo a sí mismo o retirada (pid 0).
- `sys_poll_key` exige la concesión de ENTRADA antes de leer/reclamar el teclado → `-EACCES` sin ella (uid 1001 incluido root sin concesión).
- `ioport` y `mmap_device` exigen la concesión correspondiente: root **sin** concesión recibe `-1` (TEST 4943).

## 2. Quién concede en el sistema (los tres puntos de siembra)

1. **init** (`userland/bin/init/src/main.rs`): `grant_desktop_self()` en el HIJO, antes del `execve` de `portix-wm`: MMIO del framebuffer (`max(0x40_0000, pitch·height)`) + ENTRADA.
2. **Consola** (`kernel/src/console/terminal/commands/mod.rs`): al lanzar `run portix-wm` le concede MMIO del fb (FB_MODE.phys) + ENTRADA; ENTRADA a `portix-bench` y `test_posix`.
3. **Sondas** (`test_posix`): `grant_self_keyboard()` (`ipc_and_irq_probes.rs`: `syscall!(358, self, 0, 0x60, 1)` + `syscall!(358, self, 2, 1, 0)` + entrada) usada por t175/víctima/t186×2/hijo lockless/t191×2; `grant_screen_self()` (`wayland_and_drm_probes.rs`: FB_INFO → MMIO `max(0x40_0000, pitch·height)` + ENTRADA) en los tres fork+execve de `portix-wl` (×2 wayland + t249).

**El hijo de la ráfaga (hallazgo de la certificación).** `portix-bench keys` hace `fork()` y el HIJO es el lector (`[KEYS] ready … cpu=1`); como el fork no hereda, el hijo pedía `sys_poll_key` sin concesión → `-EACCES` → `[KEYS-FAILURE] recibidos=0`, y los 2000 bytes sin consumir de la serie contaminaban la línea de órdenes siguiente (`Cargando: /bin/333urun`, `Cargando: /bin/abcdef…run`), colgando en cadena los nueve arranques de WM del trozo `languages` de la CI nocturna. Arreglo (`5ac0ac8`): el **padre concede** la ENTRADA al hijo lector (`sys_grant_device(hijo, input)` — acto auditado `[GRANT] pid 7 input`), y el padre de la prueba T-247 concede pantalla + ENTRADA al `portix-wm` que ejecuta (`[T247]`). Después: `[KEYS-OK] 2000 bytes en orden, ninguno perdido ni repetido` y los WM arrancan limpios.

## 3. Pruebas

- **TEST 5032** (`tests/suite/dev_grants.rs`): (a) EINVAL/ESRCH/idempotencia; (b) autoconcesión de ports 0x80 + EACCES tras revoke; (c) hijo uid 1001: todo `-1` sin concesión; (d) hijo concedido por tubería → lectura 0x80 → 0; (e) revocación en vivo; (f) IRQ 7 concedida → `REG_IRQ(7, self)` 0 y `REG_IRQ(9)` `-1`.
- **TEST 4943**: hijo uid 1001 con 5 `EPERM` + `BLOCK_READ` `-38`; root SIN concesión `-1` en `ioport`/`mmap_device`; `privileged.rs`: get/revoke de sí mismo `-1` (pid 0 → EINVAL).
- Las concesiones quedan en la serie: `[GRANT] pid 2 mmio 0x00000000FD000000+0x400000`, `[GRANT] pid 7 input`.

## 4. Certificación

| corrida | commit | resultado |
|---|---|---|
| rápida del push | `aa95f08` | ISO 2893/2893/0 (run 51258893692) |
| rápida del arreglo | `5ac0ac8` | ISO + ring3 + base + check_repo + imágenes success |
| local `--only portix-store` (TCG) | `5ac0ac8` | ráfaga `[KEYS-OK] 2000`, WM Terminal/stty/T-227 ×2/T-229 ×4 PASS (11 FAIL ambientales sin siembra) |
| `[full suite]` | `3e82014` | cert **3306/3306/0** (run `51674680638`) |

Los nocturnos del 23 y 24 de diciembre sobre `aa95f08` fallaban en el trozo `languages` (159/143/16: 9 WM «SIN listo», T-227 ×2, stty, ráfaga `recibidos=0`): era la cascada del hijo sin concesión, arreglada con `5ac0ac8`.

## 5. Trazabilidad

| commit | qué |
|---|---|
| `aa95f08` | núcleo: DevGrant + GRANT/REVOKE_DEVICE (358/359), grant_check/grant_covers, REG_IRQ por concesión, `sys_poll_key` con ENTRADA, fork/execve; siembra init/consola/portix-wl; sondas y TEST 5032 |
| `5ac0ac8` | portix-rt: `sys_grant_device`/`sys_revoke_device`; portix-bench: concesión del padre al hijo lector (ráfaga) y al portix-wm de T-247 |
