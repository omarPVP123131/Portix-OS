# Portix OS — README Técnico Completo y Auditoría Honesta

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Actualización 2026-12-01 (v2.1.1).** Versión vigente **2.1.1**: red en
> VirtualBox (PCnet) y KVM (virtio-net), escritorio simple y real (lo decorativo
> se retiró: `docs/ESCRITORIO.md`), Portix ya no escribe en discos ajenos, disco
> IDE por DMA y certificación 3860/3860 en la CI con KVM (`CHANGELOG.md`).

> **Actualización 2026-11-28 (v2.1.0).** Versión vigente **2.1.0**: cuatro
> imágenes (`portix.img` BIOS+UEFI, `portix.iso` híbrida con persistencia e
> `install`, `.vdi`, `.vmdk`), `dmesg`, `kernel.elf` con símbolos, arranque real
> en QEMU en la CI y atestación de procedencia (`CHANGELOG.md`). Las
> referencias a `portix-uefi.img`, `portix-dual.img` o `portix-ventoy-sim.img`
> de más abajo son de la foto del 2026-11-16: esas imágenes ya no existen.

> **Actualización 2026-11-28 (v2.0.0).** Esta auditoría es una foto del
> 2026-11-16 y se conserva como tal. Desde entonces: la versión del producto
> es **2.0.0 «Chronos»** (tag `v2.0.0` publicado; núcleo y `portix-rt`
> unificados a `2.0.0`); el **Hito 2 está cerrado** con la sonda del
> ecosistema GUI en 8/8 y recertificación 3860/3860 (la sección 8 describe el
> estado previo, ya superado); la imagen trae GNU bash 5.2 y nano 8.4 con una
> terminal real en el escritorio (`docs/BASH_Y_TERMINAL.md`); la ABI Linux
> traduce 168 llamadas (`docs/ABI_SYSCALLS.md`), y la CI construye y publica
> todas las imágenes (`.github/workflows/build.yml`).

> **Documento de auditoría generado el 2026-11-16** sobre el árbol commiteado en
> `/home/user/portix-os`, rama `wayland-gtk4-gui-sdk`, commit
> `09869ee62c4eb4e7750cfc01f300234a71d681dc`.
> Todo lo afirmado aquí se distingue en tres niveles: **verificado hoy**,
> **certificado históricamente en el repo** y **presente en código pero no
> certificado**. Lo que no está probado se dice que no está probado.

---

## 1. Qué es Portix OS (sin humo)

**Portix OS** es un **sistema operativo experimental x86_64 escrito desde cero**,
con núcleo *freestanding* en **Rust `no_std`** (sin crates externas en
`kernel/Cargo.toml`), cargadores propios **BIOS** (ensamblador) y **UEFI**
(Rust), y un espacio de usuario en **Ring 3** también en Rust.

- **Versión del producto y del núcleo** (al 2026-11-16): `1.0.0`. **Vigente:
  `2.1.1`** (`kernel/src/version.rs`, tags `v1.0.0`
  (`d32c4a1`), `v2.0.0`, `v2.1.0` y `v2.1.1` (con imágenes en la release); ver
  `docs/VERSIONADO.md`).
- **Autor:** Omar Palomares Velasco. **Licencia:** GPL-3.0.
- **Madurez: experimental.** No es una distribución Linux, **no es un sistema
  para producción** y **no ofrece compatibilidad universal** con binarios
  Linux o Windows.
- **Arquitectura híbrida** (así lo declara el propio repo): hay servicios y
  programas en Ring 3, pero controladores y subsistemas siguen en Ring 0.
  **No es un microkernel puro** y no debe promocionarse como tal.
- La validación existente es **casi exclusivamente en QEMU** (dispositivos
  emulados). **No hay validación sistemática en hardware físico.**

### Tamaño real del código (medido hoy)

| Componente | Líneas |
|---|---:|
| Kernel Rust (`kernel/src/**/*.rs`) | 88 729 |
| Userland Rust (`userland/**/*.rs`) | 90 612 |
| Scripts Python (build, runner, sondas, tests) | 37 997 |
| Total Rust + Python + C + ensamblador | ≈ 296 000 |
| Ficheros `.rs` / `.py` / `.c` / `.md` | 449 / 239 / 66 / 59 |
| Programas de usuario (`userland/bin/`) | 135 |
| Sondas QEMU (`scripts/**/sonda_*.py`) | 75 |
| Ficheros de tests de host (`scripts/test_*.py`) | 59 |
| Documentos en `docs/` | 51 `.md` |

Los dos ficheros más grandes son un riesgo de mantenibilidad conocido:
`kernel/src/syscall/mod.rs` (**15 643 líneas**) y
`kernel/src/process/mod.rs` (4 908 líneas). El roadmap del propio proyecto
pide dividirlos.

---

## 2. Cómo se verificó esta auditoría (hoy, 2026-11-16)

| Comprobación | Resultado |
|---|---|
| Inspección de código y conteos | OK Hecha (tablas de arriba salen del árbol) |
| Suite de host `python3 -m unittest discover -s scripts -p 'test_*.py'` | Aviso **503 tests: 496 OK, 6 *skipped*, 1 ERROR** (ver §10.1) |
| Inventario ABI `scripts.test_abi_inventario` | OK **8/8 OK** |
| Compilación completa `scripts/build.py --no-run --no-vm --no-iso` | OK **RC=0 hoy** — genera `portix.img`, `portix-uefi.img`, `portix-dual.img`, `portix-ventoy-sim.img` |
| Suite completa QEMU (la histórica **3857/3857**) | ⏸ **No re-ejecutada hoy**; es un resultado histórico registrado en `CHANGELOG.md`, no una medición de esta auditoría |
| Hardware físico | X No probado |

> El toolchain (Rust nightly en `/opt/devtools`, QEMU, NASM) **no forma parte
> del repo** y debe reinstalarse en cada entorno nuevo (`bootstrap.sh` /
> `QUICKSTART.md`). Sin él, el build de hoy no habría sido posible.

---

## 3. Funcionamiento técnico (cómo funciona por dentro)

### 3.1 Arranque

- **BIOS:** `boot/boot.asm` + `boot/stage2.asm` cargan el kernel en la
  dirección física `0x200000` y preparan el modo largo.
- **UEFI:** cargador en `boot/efi/` (Rust) que lee el kernel, obtiene
  framebuffer y mapa de memoria y construye `PortixBootInfo`.
- El kernel está enlazado en **mitad superior**: offset virtual
  `0xFFFFFFFF80000000` (`kernel/linker.ld`, debe coincidir con
  `mem::paging::KERNEL_VMA_OFFSET`). El trampolín `_start`
  (`kernel/src/main.rs`) limpia `.bss`, mapea 1 GiB físico con páginas de
  2 MiB, instala PML4[511], recarga CR3 y salta a la dirección virtual alta;
  `verificar_mitad_superior()` detiene la CPU con `[HH-FALLO]` si el mapa es
  incoherente.
- Sólo x86_64. El antiguo `boot/efi/BOOTAA64.EFI` (un PE32+ ARM64 de marcador
  sin núcleo detrás) se retiró en la 2.2.0.

### 3.2 Núcleo (`kernel/src/`, híbrido Ring 0 + servicios Ring 3)

Subsistemas: `arch` (ISR, trampolines SMP), `mem` (paginación x86_64,
asignadores, COW, `mmap` perezoso con materialización en #PF), `process`
(procesos Ring 3, planificador, señales —1476 líneas solo en `signals.rs`—,
hilos, futex incl. `FUTEX_WAKE_OP`/PI), `syscall`, `fs` + `drivers/storage`
(VFS, ext2, FAT32, ramfs, procfs; módulos de ext4/NTFS/exFAT/LUKS/FUSE
**experimentales**), `drivers` (ATA/AHCI/NVMe, xHCI, e1000, HDA, PCI/ACPI,
DRM/VBE), `net` (TCP, UDP, IPv6, DHCP, DNS, socket; WireGuard/XDP
**experimentales**), `ipc`, `security` (filtro de paquetes, TPM2 PCR),
`graphics`/`ui` (ventanas, fuentes TTF, servidor Wayland en kernel —histórico—),
y módulos de investigación (`wasm`, `containers`, `lkm`, `microkernel`,
`crypto`) cuya presencia **no** equivale a soporte terminado.

Seguridad real y sus límites: NX por páginas (`EFER.NXE`, `paging.rs`),
validación de punteros de usuario y `copy_*_user`. El kernel contiene
**964 bloques `unsafe` en 71 ficheros**: Rust reduce clases de errores en
código seguro, pero **no** elimina UAF/double-free/desbordamientos en un
kernel *freestanding*. **No existe una auditoría de seguridad externa
completa** (hay `docs/AUDITORIA_EXTERNA.md` y auditorías de verificabilidad
propias, que no son lo mismo que una auditoría de terceros).

### 3.3 Las dos ABI (el punto técnico más delicado)

Portix tiene **dos puertas de entrada incompatibles entre sí**, elegidas por
la instrucción, no por una bandera (`kernel/src/arch/isr.asm`):

| Puerta | Instrucción | Despachador | Quién entra |
|---|---|---|---|
| Nativa Portix | `int 0x80` | `syscall_dispatch()` → tabla `numbers.rs` (**354 constantes**) | Userland propio |
| Linux x86-64 | `syscall` | `linux_syscall_match()` | ELF de distro sin modificar |

Inventario generado desde el código (`docs/ABI_SYSCALLS.md`, regenerable con
`scripts/generar_abi_doc.py`):

- **354** constantes nativas, todas con brazo en el despachador.
- **159** llamadas Linux traducidas explícitamente; **216** devuelven
  `-ENOSYS (38)` y se contabilizan.
- **333** números significan *otra cosa* en cada tabla (p. ej. el `2` nativo
  es `SYS_GETPID` y en Linux es `open`). Delegar entre capas sin traducir ya
  causó un fallo real (T-038, `socketpair`).

**159 traducciones ≠ compatibilidad con “todo Linux”.** La prueba útil es
ejecutar un binario identificado, con su cargador, dependencias y versión.

### 3.4 Userland y compatibilidad Linux (lo ya demostrado, con límites)

- Runtime propio `userland/crates/portix-rt`, shell nativa (`userland/bin/sh`),
  135 programas: utilidades coreutils, `pkg`, `curl`, `git`, `make`, `gcc`
  nativos, `dbg`, `strace`, navegador/juegos/herramientas propias, etc.
- **Gestor de paquetes `pkg`** (`userland/bin/pkg/src/`): instala **`.apk` de
  Alpine** y **`.deb` de Debian** reales, con verificación SHA-256, firma
  (RSA/PGP), resolución de dependencias y `Provides:` virtuales, descarga
  HTTPS con caché local. Limitaciones escritas en los tickets: no evalúa
  restricciones de versión (`>=`, `<`), no ejecuta scripts
  pre/post-instalación, sin `pkg upgrade`, una sola arquitectura (x86_64),
  `.rpm`/Fedora **fuera**.
- **Casos Linux concretos certificados históricamente** (cada uno con su
  sonda y límites en `docs/TICKETS.md`/`CHANGELOG.md`): BusyBox, musl y
  glibc, GCC de Alpine compilando dentro de Portix, C++/Rust/nasm/CPython y
  OpenJDK ejecutados (Java con historia de regresiones, ver §9), `curl`,
  OpenSSL y `dbus-daemon` oficial de sesión.
- **Hito gráfico 1 (commiteado, certificado 2026-11-16):** compilar y
  ejecutar **dentro de Portix** apps Linux reales sobre **Wayland**
  (`libwayland-client`, `xdg-shell`, `wl_shm`, Cairo) y **GTK 4**
  (`GtkApplication`, CSS, GSK Cairo) usando la cadena Debian *trixie*
  (GCC 14.2, wayland 1.23.1, cairo 1.18.4, gtk 4.18.6, dbus 1.16.2) sin
  modificar los binarios de la distro. Detalle en
  `docs/COMPILACION_GUI_LINUX.md`. Compositor propio: `portix-wl`
  (1819 líneas) + gestor de ventanas `portix-wm` (2004 líneas) + bus
  `portix-bus`.
- **`/dev/dri/card0`** acotado (discovery, dumb buffers, FB, SETCRTC sobre
  backend VBE) y **`kmscube` oficial de Debian ejecutado con EGL 1.5 +
  llvmpipe** (render por software). Explícitamente: **no es certificación
  DRM general ni aceleración GPU**.

### 3.5 Construcción y pruebas

- `scripts/build.py` construye kernel + userland + imágenes BIOS/UEFI/dual
  (reproducibilidad bit a bit cerrada en T-010 para las imágenes medidas,
  con SHA-256 publicados en su momento).
- Pruebas en tres capas: **host** (unittest, estado en §2), **sondas QEMU
  dirigidas** (75) y **suite QEMU completa** (histórica 3857/3857, RC=0,
  sobre árbol e imagen identificados; no re-ejecutada en esta auditoría).
- La regla del proyecto (y la de este documento): *implementado* = existe el
  camino de código; *probado* = existe una prueba que puede fallar, con
  entorno e imagen identificados.

---

## 4. Qué existe y está probado (base promocionable)

1. Sistema operativo x86_64 **desde cero** en Rust `no_std`, arranque
   **BIOS y UEFI** dual, kernel en mitad superior, SMP real probado en QEMU.
2. Procesos Ring 3, señales, hilos, futex, IPC, memoria con COW y `mmap`
   perezoso, protección `mprotect`/`MADV_DONTNEED` con controles negativos.
3. VFS con **ext2, FAT32, ramfs y procfs** funcionales.
4. Red en QEMU (TCP/UDP/IPv6/DHCP/DNS) y drivers emulados
   (ATA/AHCI/NVMe, xHCI USB, e1000, HDA).
5. **Doble ABI** medida: 354 nativas + 159 Linux traducidas, 216 en `ENOSYS`
   contabilizado (nada se finge implementado: lo que falta devuelve error).
6. **Ejecución de binarios Linux reales sin modificar** en casos concretos
   y documentados (BusyBox, glibc/musl, GCC, CPython, OpenJDK, curl,
   dbus-daemon…), e **instalación de paquetes `.apk`/`.deb` reales** con
   verificación criptográfica.
7. **Compilación y ejecución gráfica Linux dentro del propio SO**
   (Wayland+Cairo y GTK4, Hito 1 commiteado y certificado) con compositor
   y WM propios en Ring 3.
8. Disciplina de verificación inusual: 48 tickets técnicos con causa raíz,
   sondas A/B, controles negativos, imágenes identificadas por SHA-256 y
   documentación que separa *hecho / parcial / pendiente*.

## 5. Qué existe en código pero NO está certificado (experimental)

Vulkan/raytracing/WebEngine en kernel, WASM, contenedores, módulos
cargables (LKM), WireGuard/XDP, TPM, Bluetooth/Wi-Fi, ext4/NTFS/exFAT/LUKS/
FUSE, puertos AArch64 y RISC-V, drivers reiniciables en Ring 3 (T-008,
pendiente), actualización atómica A/B (T-009, pendiente), Wine (T-007,
condicionado). **Nada de esto debe anunciarse como funcionalidad
terminada.**

## 6. Qué falta (lista honesta)

- **216 syscalls Linux sin traducir** (~58 %): la compatibilidad es parcial
  por diseño medible, no universal.
- **Hardware físico**: sin matriz de equipos probada; todo lo publicado es QEMU.
- **Seguridad**: sin auditoría externa completa; 964 bloques `unsafe` por
  revisar/acotar (está en el roadmap).
- **Paquetes**: sin restricciones de versión, sin scripts de instalación,
  sin `upgrade`, sin `.rpm`, una arquitectura.
- **Gráficos**: sin aceleración GPU; DRM acotado a VBE + llvmpipe por software.
- **Release engineering**: sin tags SemVer publicados, sin artefactos de
  release en el repo, la rama gráfica (`wayland-gtk4-gui-sdk`, **12 commits
  por delante de `master`**) **aún no está fusionada a `master`**.
- **CI**: el badge del README apunta a `.github/workflows/ci.yml`, pero
  **ese *workflow* no existe en el árbol** (`.github/` solo contiene
  `CODEOWNERS`). La CI anunciada no está en el repo tal como está commiteado.

## 7. Deuda y defectos abiertos conocidos

De 48 tickets, los relevantes aún abiertos (texto literal de `docs/TICKETS.md`):

- **T-006** Wayland/`/dev/dri`: *en curso*; kmscube por software hecho, no es
  certificación DRM general.
- **T-007** Wine: condicionado. **T-008/T-009**: pendientes (drivers Ring 3
  reiniciables; actualización A/B).
- **T-027**: SIGSEGV intermitente de HotSpot (Java) atribuido y con arreglo
  puesto, pero **arreglo NO verificado por ejercicio**.
- **T-015/T-028/T-043**: causa medida/corregida, con matices de cierre en
  sonda, no todos recertificados en suite completa posterior.
- T-005b recuerda que Java cerró históricamente (b201) **con regresiones
  abiertas después** (T-031/T-033, ya cerradas en sonda/suite según tickets):
  la compatibilidad JVM ha sido frágil históricamente y debe vigilarse.

## 8. Hito 2 (ecosistema Qt6/CMake/Meson/SDL2/EGL/multiventana): estado real

> **Superado el 2026-11-28:** el trabajo se reintegró en el repositorio y la
> sonda completa certificó 8/8 (release v2.0.0). Lo siguiente es el estado
> del 2026-11-16.

**Esto es lo más importante para promocionar con verdad:**

- El Hito 2 se desarrolló en un árbol de trabajo **fuera del repo**
  (`/var/tmp/...`) que **ya no existe en el entorno actual** (solo persiste
  `/home/user`). Esos cambios **nunca se commitearon** a `portix-os`.
- Durante esa sesión de desarrollo hubo resultados parciales reales
  (p. ej. CMake configurando y Meson compilando/ejecutando un proyecto en
  el invitado), pero la **sonda de ecosistema completa nunca llegó a
  certificar**: su última medición registrada fue
  `2a_compilacion_base=False` y el proceso quedó sin resultado final.
- Por tanto, a fecha de esta auditoría: **Qt6, CMake/Meson/Ninja como flujo
  certificado, SDL2, EGL/GLES2 y la multiventana con portapapeles NO son
  funcionalidades del producto commiteado** y **no deben promocionarse**
  hasta re-integrar el trabajo, commitearlo y pasar la sonda completa
  sobre una imagen identificada. La base sobre la que se construía (Hito 1
  Wayland/GTK4/D-Bus) **sí** está commiteada y certificada.

## 9. Inconsistencias encontradas por esta auditoría

1. **`readme.md` dice 156 traducciones Linux; el inventario generado
   (`docs/ABI_SYSCALLS.md`) dice 159.** El generado manda (es el que pasa
   `test_abi_inventario` 8/8): hay que corregir el README.
2. **`docs/PORTIX_STATUS_REAL_VERIFICADO.md` está fechado el 2026-11-02** y
   cita 156: quedó desactualizado respecto a la ABI actual.
3. **Badge de CI sin *workflow* en el árbol** (ver §6).
4. Documentación fechada en noviembre de 2026 convive con el calendario del
   proyecto; las fechas son las que el propio repo registra.

## 10. Problemas verificados hoy

### 10.1 Suite de host: 1 ERROR en clon limpio

```
ERROR: test_t033_exit_contract_host (ImportError al importar)
  File "scripts/test_t033_exit_contract_host.py", line 41
    (ROOT / "docs/evidencias/t033-lifecycle/exit-contract-host.rs").write_text(...)
FileNotFoundError: el directorio docs/evidencias/t033-lifecycle no existe
```

El test **escribe un fichero sin crear el directorio padre**. En el árbol de
desarrollo histórico el directorio existía y el test pasaba (de ahí los
“503 OK” de otros registros); en un clon limpio, **la suite de host no está
verde: 496 OK / 6 skipped / 1 error**. Es un defecto menor y localizado
(arreglo de una línea: `mkdir(parents=True, exist_ok=True)`), pero hasta
commitearlo, **`check_repo.py` devuelve FAIL** y eso es lo que un tercero
que clone el repo va a ver. Se deja constancia sin maquillar.

### 10.2 Lo que hoy sí quedó verde

- `test_abi_inventario`: **8/8 OK**.
- Build completo: **RC=0**, imágenes BIOS/UEFI/dual generadas hoy.

## 11. Cómo construirlo y probarlo (terceros)

```bash
sudo apt-get install -y nasm qemu-system-x86 qemu-utils binutils xorriso \
  mtools dosfstools ovmf e2fsprogs openssl python3 python3-venv python3-pip
rustup toolchain install nightly --profile minimal --component rust-src,rustfmt
python3 -m venv .venv && source .venv/bin/activate
pip install -r requirements-dev.txt

python3 scripts/check_repo.py                 # hoy: FAIL por §10.1
python3 scripts/build.py --no-run             # build completo (hoy: RC=0)
python3 scripts/build.py --no-run --no-vm --no-iso
```

Más detalle en `QUICKSTART.md`, `PREREQUISITES.md`, `docs/BUILD.md`,
`docs/BOOT.md` y `CONTRIBUTING.md`.

## 12. Roadmap (el del repo, no promesas nuevas)

Prioridades declaradas: reproducibilidad desde clon limpio y CI real,
documentación coherente (implementado/experimental/planeado), dividir
`syscall/mod.rs`, acotar `unsafe`. Hitos: validación QEMU continua,
compatibilidad Linux **medible** (programa a programa), estabilidad de
memoria/señales/SMP, y por último hardware físico. Wayland completo,
Vulkan, WASM y contenedores permanecen **en investigación**.

## 13. Qué se puede decir en público (y qué no)

OK «Un sistema operativo x86_64 experimental, desde cero, en Rust, que
arranca en BIOS y UEFI, ejecuta binarios Linux reales concretos sin
modificarlos, instala paquetes Debian/Alpine reales y compila y ejecuta
aplicaciones Wayland/GTK4 dentro de sí mismo — todo verificado en QEMU
con sondas reproducibles.»

X «Compatible con Linux/Windows», «listo para producción», «probado en
hardware real», «aceleración gráfica/Vulkan», «Qt6/SDL2/CMake certificados»,
«microkernel», «auditado en seguridad», «suite 100 % verde en clon limpio
hoy». Ninguna de esas frases está respaldada por el árbol auditado.

---

*Fin de la auditoría. Fuentes: el propio código, `docs/ABI_SYSCALLS.md`
(generado), `docs/TICKETS.md`, `CHANGELOG.md`, `ROADMAP.md`,
`docs/PORTIX_STATUS_REAL_VERIFICADO.md` y las ejecuciones del 2026-11-16
citadas en §2 y §10. Cualquier afirmación comercial debería remitir a la
sonda o test concreto que la respalda; si no existe, no debe hacerse.*
