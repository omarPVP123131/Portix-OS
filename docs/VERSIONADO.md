# Versionado y releases de Portix OS

> **Estado:** vigente · **Depende de:** [RFC-0003](plan/rfc/RFC-0003-orden-de-trabajo.md) · **Revisado:** `c27f1b9`

Las **reglas** están en [RFC-0003](plan/rfc/RFC-0003-orden-de-trabajo.md): qué significa cada
número (sección «Versiones») y cómo se publica (sección «Publicación»). Este documento cuenta
cómo se hace y qué se publicó. La versión publicada, la que está en desarrollo y el total
certificado están en [`estado.json`](estado.json).

## Qué significa cada número (desde la 2.2.0)

| Número | Sube cuando… |
|---|---|
| Mayor | se rompe la ABI nativa o el formato en disco (la de Linux no se rompe nunca) |
| Menor | se cierra una etapa del plan con su certificación, o una línea de producto completa después de la etapa B |
| Parche | solo arreglos sobre una versión publicada |
| Candidata (`-rc.N`) | el trabajo está hecho y falta certificar |

`scripts/subir_version.py` aplica el freno: se niega a subir la menor si quedan tickets abiertos en
sus etapas, y la mayor si no se nombra una RFC aprobada que rompa la ABI (`--rompe NNNN`).
`--simular` también frena.

## Dónde vive la versión

| Fuente | Constante |
|---|---|
| `kernel/src/version.rs` | `PORTIX_VERSION`, `PORTIX_VERSION_MAJOR/MINOR/PATCH` (banner, `uname`, `/etc/os-release`, escritorio). Es la referencia. |
| `userland/crates/portix-rt/src/version.rs` | `PORTIX_VERSION` (herramientas de usuario: `pkg`, `httpd`, `gcc`, `make`…) |

Muchos programas imprimen además su versión (`httpd --version`, `pkg`,
`uname`…). **No se cambian a mano:** `python3 scripts/subir_version.py X.Y.Z`
sustituye todos los sellos del código (núcleo, userland, `Cargo.toml` y
`Cargo.lock`, `build.py`) y respeta las menciones históricas («[2.1.0]»,
«desde 2.1.0»); `--simular` enseña qué cambiaría y `--comprobar` falla si queda
algún sello de una versión anterior (lo ejecutan la CI y `check_repo.py`).
`headless_runner.py` lee la versión de `version.rs`. La suite comprueba que
todo coincide (`uname`, `run uname`, `cat /etc/os-release`, `test_ui` y el
TEST 2651 de `test_posix`).

## Versiones publicadas

| Tag | Commit | Contenido |
|---|---|---|
| `v1.0.0` | `d32c4a1` | Estado **certificado** de referencia: triaje + saneamiento + T-006 + Shell real + entorno. MASTER-PASS 3860/3860/0 ×2 (logs `cert_full_2/3` en Drive). |
| `v2.1.1` | 2026-12-01 | Red con PCnet (VirtualBox) y virtio-net, DNS del DHCP; escritorio simple y real (seis iconos, Monitor con datos reales, bash como terminal); el autotest de discos y el registro A/B ya no escriben en discos ajenos; `setfsuid` seguro; disco IDE por DMA, ext2 por tramos y por lotes; CI con suite rápida y completa en 4 trozos con KVM; `/proc/cpuinfo` real; repetir el tag actualiza las imágenes. Certificación 3860 con KVM. |
| `v2.1.0` | 2026-11-28 | Cuatro imágenes (`portix.img` BIOS+UEFI, `portix.iso` híbrida con persistencia e `install`, `.vdi`, `.vmdk`) + `kernel.elf` con símbolos; arreglos de `cat`, `grep`, `head`/`wc` con stdin, `cp`/`od`, doble clic, `df`, mapa de memoria UEFI; `dmesg`; arranque real en QEMU en la CI; atestación Sigstore. Re-certificación 3860. |
| `v2.0.0` | ver abajo (2026-11-28) | Sonda `sonda_ecosistema_gui_linux.py` con pasos 0-8 certificados (SDKs, compilación base, ecosistema Qt6/SDL2/EGL, Qt6 Studio en portix-wm, multiventana+portapapeles, SDL2 Wayland, EGL 120 fps, `GSK_RENDERER=gl`) + re-certificación 3860 limpia + familia de deadlocks cerrada. |

### Hasta la 2.1.1

Hasta la 2.1.1 los números subían por hito de trabajo: `v2.0.x` para mantenimiento y `v2.x.0`
para hitos del roadmap gráfico (`docs/historico/ROADMAP_WAYLAND_HYBRID_300.md`). Desde la 2.2.0
manda la tabla de arriba; las versiones ya publicadas no se renumeran. El trabajo posterior a un
tag se acumula en la sección `[Sin publicar]` del `CHANGELOG.md` hasta su release.

## Cómo se publica una release

1. `python3 scripts/subir_version.py X.Y.Z` (si frena, falta cerrar tickets; y compilar:
   actualiza los `Cargo.lock`); mover las entradas de `[Sin publicar]` a una sección con
   versión y fecha en `CHANGELOG.md`; poner al día `ROADMAP.md`, `readme.md` y
   esta página.
2. `python3 scripts/check_repo.py` en verde, y una suite completa en la CI sobre
   ese commit (`[suite completa]` en el mensaje) para no gastar el tag.
3. `git tag -a vX.Y.Z -m "..." && git push origin vX.Y.Z`. El primer paso de la
   CI exige que el tag sea la versión de `kernel/src/version.rs`.
4. El workflow `.github/workflows/build.yml` construye en GitHub las imágenes
   de `scripts/build.py`, **las arranca en QEMU** (`scripts/ci_arranque.py`:
   img y la ISO, BIOS y UEFI; si no llegan a PID 1 con la raíz montada, no hay
   release), genera la **atestación de procedencia** (Sigstore) y lo adjunta
   todo, con el código fuente, a la release (que crea con notas generadas si no
   existe y nunca deja en borrador):

| Asset | Contenido |
|---|---|
| `portix.img.xz` | el disco (BIOS y UEFI; 2 GB descomprimido, xz por el límite de 2 GiB por asset) |
| `portix.iso` | ISO híbrida BIOS+UEFI con la raíz en RAM, persistencia opcional e `install` |
| `portix.vdi`, `portix.vmdk` | `portix.img` para VirtualBox / VMware |
| `kernel.elf.xz` | núcleo con símbolos (`addr2line`, `gdb`) |
| `portix-os-X.Y.Z-src.tar.gz`, `.zip` | `git archive` del commit construido |
| `SHA256SUMS`, `LEEME-ARTEFACTOS.md` | sumas e instrucciones |

### Actualizar una versión

> **Suspendido** hasta que se responda la pregunta 4 de RFC-0003: un arreglo de código choca con
> SemVer (para eso está el parche) y una versión publicada debería ser siempre el mismo código.
> Mientras tanto no se repite ningún tag. Lo de abajo describe cómo funciona la CI.

Para corregir una versión ya publicada **sin subir el número** (un arreglo que
no merece una 2.1.2, unas imágenes que salieron mal), se repite el tag:

```bash
git tag -f v2.1.1 <commit>            # normalmente, el master con el arreglo
git push -f origin refs/tags/v2.1.1
```

La CI hace lo mismo que la primera vez (construir, arrancar en QEMU, suite
completa y certificación) y, como la release ya existe:

- sustituye cada fichero por el nuevo (`gh release upload --clobber`);
- **borra** los ficheros de la release que este run ya no genera, para que
  nunca convivan imágenes de dos commits;
- sube el `SHA256SUMS` nuevo y una atestación nueva para cada fichero;
- deja las notas de la release y sustituye la sección «Imágenes» por otra con
  el commit, la fecha y el run, y el aviso «Imágenes **actualizadas** sin
  cambiar el número de versión».

Si la certificación falla, la release se queda como estaba. Si el tag se mueve
otra vez mientras el run trabaja, ese run no publica y lo hace el del commit
nuevo. El código del commit tiene que seguir diciendo esa versión (un master que
ya es 2.2.0 no se puede etiquetar como v2.1.1). Cuando el cambio altera lo que
el usuario ve o la ABI, es una versión nueva, no una actualización.

Lo mismo se consigue sin mover el tag con «Run workflow» sobre una rama y el
campo `tag` relleno: las imágenes se construyen desde esa rama y se adjuntan a
la release de ese tag con las mismas reglas.

Cada push a `master` y cada pull request dejan los mismos ficheros como
artefactos del workflow durante 14 días.

### Verificar una descarga

Las sumas comprueban que el fichero no se corrompió; la atestación, que lo
construyó este repositorio en GitHub Actions a partir de un commit concreto
(sin claves que custodiar: Sigstore firma con la identidad OIDC del workflow):

```bash
sha256sum -c SHA256SUMS --ignore-missing
gh attestation verify portix.iso --repo omarPVP123131/Portix-OS
```

## Política de GitHub

- **El repo publica sólo código** (kernel, boot, scripts, docs, tests).
- **Las imágenes del sistema (~2 GB) NO van al repo** (`*.img`, `*.iso`,
  `*.vdi`, `*.vmdk` y `build/` están en `.gitignore`): las genera la CI y se
  publican como assets de la release.
- Cada tag lleva notas de release con: estado de certificación (puntos de la
  sonda), defectos conocidos abiertos y enlaces a los logs de evidencia (Drive).

## Etiquetas de épicas que no son versiones

Varias cadenas del núcleo, de `userland/bin/*` y de los antiguos ejecutores de
pruebas (`riscv64_runner.py`, `arm64_runner.py`, `build_aarch64.py`, retirados
en la 2.2.0) usaban rótulos como
«v3.1 Aether», «v4.0 Cosmos», «v5.0 Hyperion» o «v6.0 Chronos». Son **nombres
de bloques de épicas** de la etapa de roadmap de 4.000 fases (ver
[`historico/AUDITORIA_EXTERNA.md`](historico/AUDITORIA_EXTERNA.md) §5.1 y
[`historico/BITACORA_HISTORICA.md`](historico/BITACORA_HISTORICA.md)), **no versiones del
producto**: nunca se publicó una 3.x, 4.x, 5.x ni 6.x. La versión del producto
es siempre la de la tabla de arriba.

En la 2.2.0 (limpieza de lo falso) se retiran: los tres ejecutores
multiarquitectura y `boot/efi/BOOTAA64.EFI`, `interactive_runner.py`,
`recertify.py` y `consagracion_probe.py` ya no existen y `consagracion.rs`
pasa a `autocomprobacion.rs` sin esos rótulos; lo que queda está en
el plan ([`plan/TICKETS.md`](plan/TICKETS.md), RFC-0014). Las herramientas y guías
orientadas al usuario (`portix_sdk.py`, `flash_usb.py`, `portix-paint`,
`PORTIX_SDK_GUIDE.md`, `GUIA_INSTALACION_BAREMETAL.md`, `historico/ARM64_PORT_GUIDE.md`)
ya no los usan desde el 2026-11-28.

## Nota

`v1.0.0` es el commit exacto del MASTER-PASS (`d32c4a1`, 22-11-2026). El
tag no se subió en su momento; se publicó el 2026-11-28. No tiene imágenes:
ese commit es anterior a la CI.

`v2.0.0` se creó primero sobre `e736bf9` al quedar certificado el Hito 2,
pero ese commit todavía declaraba `1.0.0` y no tenía bash ni la CI de
imágenes. El 2026-11-28 se re-creó sobre `187ee46`, que incluye la
unificación a 2.0.0, bash/nano preinstalados, la CI y la documentación
auditada. Al probar esa release en VirtualBox salieron un `#PF` al arrancar
en BIOS y unas ISO sin bash; tras corregirlos, el mismo día el tag se movió al
commit de esos arreglos y la release v2.0.0 lleva las imágenes que generó
`build.yml` para él. Ver `CHANGELOG.md`.
