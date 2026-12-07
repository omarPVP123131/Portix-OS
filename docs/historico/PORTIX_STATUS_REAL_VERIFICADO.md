# Estado, verificación y límites de Portix OS

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

**Actualizado:** 2026-12-01
**Versión del árbol:** 2.1.1
**Madurez:** experimental
**Plataforma principal:** x86_64

> Nota de actualización (2026-11-28): v2.0.0 cierra el Hito 2 (ecosistema GUI
> Linux) con la sonda `sonda_ecosistema_gui_linux.py` en 8/8 y recertificación
> 3860/3860 con 0 fallos. La referencia v1.0.0 sigue siendo la suite 3860/3860
> ×2 del commit `d32c4a1` (registros `cert_full_2/3`, conservados en Drive, no
> en el repositorio). Después del tag, la imagen trae GNU bash y nano y el
> escritorio abre una terminal real (`docs/BASH_Y_TERMINAL.md`), verificado en
> QEMU pero aún no recertificado con la suite completa.
>
> v2.1.0 (2026-11-28): cuatro imágenes (`portix.img` BIOS+UEFI, `portix.iso`
> híbrida con persistencia e `install`, `.vdi`, `.vmdk`), arreglos de
> coreutils/`grep`/doble clic/`df`/mapa UEFI y `dmesg`. Verificado arrancando
> las imágenes reales en QEMU (BIOS y UEFI, `scripts/ci_arranque.py`, también
> en la CI) y usándolas como un usuario; suite completa 3860/3860, 0 fallos (2026-11-28, QEMU TCG).
>
> v2.1.1 (2026-12-01): red con PCnet y virtio-net, escritorio simple y real,
> sin escrituras en discos ajenos, disco IDE por DMA. Suite completa 3860/3860,
> 0 fallos, **con KVM** en la CI (cuatro trozos paralelos, dos CPU reales).
> Aún sin probar por el proyecto en VirtualBox ni en hardware físico.

Este documento define cómo debe interpretarse el estado del proyecto. No sustituye los resultados de una ejecución ni convierte una funcionalidad presente en el código en una garantía de soporte.

## 1. Reglas para afirmar que algo funciona

1. **Implementado** significa que existe un camino de código identificable.
2. **Probado** exige una prueba con resultado y entorno concretos, preferiblemente asociados al hash de una imagen.
3. **Verificado externamente** exige que una herramienta independiente o un tercero pueda repetir la comprobación.
4. Una prueba parcial, una ejecución con `--solo` o una captura de pantalla no certifican todo el sistema.
5. Un registro histórico ausente no es evidencia disponible. Debe indicarse como tal, no enlazarse como si estuviera publicado.
6. Los resultados en QEMU se refieren a dispositivos emulados; no se llaman validación en silicio físico.

## 2. Base implementada

El árbol contiene:

- Cargador BIOS en ensamblador y cargador UEFI en Rust.
- Núcleo Rust `no_std`, sin crates externas declaradas, enlazado en mitad superior.
- Paginación x86_64, asignadores de memoria, COW y mapeos de usuario.
- Procesos Ring 3, señales, hilos, futex e IPC.
- VFS con adaptadores ext2, FAT32, ramfs y procfs.
- Pila de red y controladores para varios dispositivos que QEMU puede emular.
- Soporte SMP y pruebas específicas de planificación, IPI y TLB.
- Runtime y utilidades propias en Ring 3.
- Capa de compatibilidad para binarios Linux x86_64 concretos.

La arquitectura es **híbrida**. Que algunos servicios se ejecuten en Ring 3 no convierte al sistema en un microkernel puro mientras controladores y subsistemas sigan en Ring 0.

## 3. Compatibilidad Linux: medición actual

La referencia es [`ABI_SYSCALLS.md`](../ABI_SYSCALLS.md), generada desde `numbers.rs`, el despachador y las entradas de ensamblador.

En el inventario actual:

- Hay constantes de una **ABI nativa Portix**, utilizada por el userland propio.
- Existen **156 llamadas Linux con traducción explícita** en `linux_syscall_match`.
- Las llamadas Linux sin traducir devuelven `-ENOSYS` y se contabilizan.
- Las dos ABI usan números distintos y no deben delegarse entre sí sin una traducción consciente.

**156 traducciones no significan compatibilidad con todo Linux.** La prueba útil es ejecutar un binario identificado, con su cargador, dependencias, versión y hash. BusyBox, musl, glibc, GCC, CPython u OpenJDK solo pueden mencionarse dentro de los casos y límites documentados en `TICKETS.md` y `CHANGELOG.md`.

Para comprobar que el documento no ha envejecido:

```bash
python3 -m unittest discover -s scripts -p 'test_abi_inventario.py'
```

## 4. Seguridad y Rust

Rust evita muchas clases de errores de memoria **en código seguro**. Un kernel freestanding contiene código `unsafe`, acceso a MMIO, ensamblador, punteros de usuario y estructuras compartidas entre CPUs; por tanto, no es correcto afirmar que el compilador elimina todos los use-after-free, double-free o desbordamientos.

Las afirmaciones de seguridad deben limitarse a mecanismos y pruebas concretas: NX, permisos de páginas, validación de rangos, controles de `copy_*_user`, fuzzing y resultados efectivamente observados. No se afirma una auditoría de seguridad completa.

## 5. Módulos experimentales

El repositorio conserva módulos de investigación y código histórico relacionado con AArch64, RISC-V, Vulkan, WASM, contenedores, TPM, WireGuard y otras funciones. Su presencia no implica soporte terminado.

Para anunciar una capacidad como disponible debe existir:

- Un camino de ejecución real.
- Una prueba positiva con salida exacta.
- Un control negativo cuando sea razonable.
- Una descripción de límites y dependencias.
- Un resultado repetible sobre una imagen identificada.

## 6. Cómo reproducir las comprobaciones

### Sin construir el sistema

```bash
python3 scripts/check_repo.py
```

Estas comprobaciones revisan unidades del anfitrión, estructura del repositorio, auditoría estática de pruebas, changelog y enlaces. No prueban el arranque.

### Construcción

```bash
python3 scripts/build.py --no-run --no-vm --no-iso
```

Una build correcta demuestra que el árbol compila y que se pueden generar imágenes; no demuestra por sí sola que el sistema funcione.

### Integración en QEMU

```bash
python3 scripts/headless_runner.py --img build/dist/portix.img
python3 scripts/headless_runner.py --rapida   # la de cada push
```

Deben conservarse los logs, el hash de la imagen y cualquier fallo. Dos pasadas verdes no eliminan los límites de cobertura ni validan hardware físico.

## 7. Límites actuales que deben permanecer visibles

- No hay compatibilidad universal con Linux, Windows, glibc, musl o gestores de paquetes.
- No hay soporte general de GPUs, Wayland completo ni de periféricos físicos arbitrarios.
- No se afirma ausencia de carreras, vulnerabilidades o fallos de aislamiento.
- No se afirma reproducibilidad bit a bit de las imágenes.
- Las evidencias históricas no incluidas en el repositorio no pueden verificarse desde un clon.
- El proyecto sigue siendo experimental y no está destinado a producción.

## 8. Documentos relacionados

- [`TICKETS.md`](TICKETS.md): defectos, pruebas y criterios de cierre.
- [`../CHANGELOG.md`](../../CHANGELOG.md): cambios actuales e historial.
- [`ABI_SYSCALLS.md`](../ABI_SYSCALLS.md): ABI generada desde el código.
- [`AUDITORIA_PRUEBAS.md`](AUDITORIA_PRUEBAS.md): reglas contra pruebas tautológicas.
- [`BITACORA_HISTORICA.md`](BITACORA_HISTORICA.md): contexto histórico.
- [`VERIFICACION_2026-11-02.md`](VERIFICACION_2026-11-02.md): resultados locales identificados y sus límites.
