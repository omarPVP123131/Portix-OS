# Portix OS — Roadmap

## Estado actual

**Versión del árbol: 2.1.0 «Chronos» (2026-11-28) · madurez: experimental · plataforma principal: x86_64.**

v2.0.0 cerró el Hito 2 (ecosistema gráfico Linux: sonda 8/8 y recertificación 3860/3860). La línea 2.0.x añadió GNU bash y nano preinstalados con terminal real en el escritorio. v2.1.0 corrige fallos reales del userland (`cat` binario, stdin en `head`/`tail`/`wc`, `cp` y `od`, `df` sobre dispositivos), unifica las imágenes en cuatro (`portix.img` BIOS+UEFI, `portix.iso` híbrida con raíz en RAM, `portix.vdi` y `portix.vmdk`), añade persistencia opcional e instalación desde la ISO, `dmesg`/`depuracion` y kernel con símbolos, y una CI que arranca las imágenes en QEMU y publica atestaciones de procedencia (Sigstore).

Portix contiene un núcleo Rust `no_std`, arranque BIOS/UEFI, memoria y procesos Ring 3, sistemas de archivos, red, SMP y compatibilidad parcial con binarios Linux. La validación publicada se centra en QEMU. La lista de capacidades y sus límites se mantiene en [`readme.md`](readme.md) y [`docs/TICKETS.md`](docs/TICKETS.md).

Este roadmap no convierte objetivos en funciones disponibles. Una tarea solo se considera terminada cuando tiene una prueba específica que puede fallar y la documentación indica sobre qué imagen se ejecutó.

## Prioridades de mantenimiento

1. **Reproducibilidad desde un clon limpio**
   - Hecho en 2.0.x: la CI (`.github/workflows/build.yml`) construye todas las imágenes y el código fuente en cada push y los publica en cada tag.
   - Añadir a la CI las pruebas de anfitrión (`scripts/check_repo.py`).
   - Añadir ejecuciones QEMU periódicas sobre imágenes identificadas por SHA-256.
   - Reducir dependencias de artefactos locales no generados por la build.
   - Imágenes reproducibles bit a bit: logrado en local (T-010); falta comprobarlo entre la CI y una máquina local.

2. **Documentación coherente**
   - Mantener `docs/ABI_SYSCALLS.md` generado desde el código.
   - Separar claramente implementado, experimental y planeado.
   - Conservar el historial sin usarlo como prueba del estado actual.
   - No reintroducir comparativas de rendimiento sin metodología y mediciones equivalentes.

3. **Mantenibilidad del núcleo y las pruebas**
   - Dividir progresivamente `kernel/src/syscall/mod.rs` por subsistemas.
   - Separar `userland/bin/test_posix/src/main.rs` en suites por área.
   - Revisar y acotar las regiones `unsafe`, documentando sus invariantes.
   - Evitar cambios de arquitectura grandes sin una regresión automatizada asociada.

## Próximos hitos técnicos

### H1 — Validación QEMU continua

- Build limpio en CI en cada cambio (hecho en 2.0.x).
- Smoke test BIOS y UEFI en las ramas principales.
- Suites completas programadas o bajo demanda, conservando logs e identidad de la imagen.
- Controles negativos para confirmar que la infraestructura detecta un boot roto.
- T-032: resolver la diferencia de SHA entre builds v3, verificar la ruta de instalación con stage2 de 6656 sectores y ampliar captura natural sin GDB. Las pruebas iniciales con stage2 de 6636 quedaron invalidadas; con imágenes corregidas, 7/7 topologías y A/B trazado 10/10 por variante. En 30 arranques no trazados por variante hubo 29/30 base y 30/30 v3 (una degradación base sin ATA); dos lotes posteriores de 10 por variante fueron 10/10. Resultado pequeño e inconcluso, sin causalidad demostrada. No integrar hasta aclarar procedencia; mantener aparte la inyección host-GDB y T-046.

### H2 — Compatibilidad medible, no universal

- Ampliar la ABI Linux según necesidades de programas reales.
- Registrar explícitamente qué binarios, versiones y cargadores se probaron.
- Mantener `ENOSYS` y la telemetría de llamadas faltantes.
- No utilizar el número de syscalls como sustituto de compatibilidad funcional.

### H3 — Estabilidad de memoria, señales y SMP

- Cerrar los defectos abiertos en `docs/TICKETS.md` con reproducción y prueba A/B.
- Aumentar escenarios de estrés y controles negativos.
- Revisar carreras, invalidación TLB, COW y validación de punteros de usuario.

### H4 — Hardware físico

- Definir una matriz pequeña de equipos y dispositivos.
- Probar arranque, almacenamiento, entrada, red y recuperación de fallos.
- Publicar resultados por máquina; no generalizar desde QEMU.

## En investigación o experimental

AArch64, RISC-V, Wayland completo, aceleración gráfica, Vulkan, WASM, contenedores y otros módulos históricos permanecen fuera de la ruta estable hasta que tengan alcance, criterios de aceptación y pruebas independientes.

## Referencias

- [`docs/TICKETS.md`](docs/TICKETS.md): trabajo técnico detallado y deuda conocida.
- [`CHANGELOG.md`](CHANGELOG.md): cambios y resultados acotados por build.
- [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md): inventario ABI actual.
- [`docs/BITACORA_HISTORICA.md`](docs/BITACORA_HISTORICA.md): contexto histórico.
