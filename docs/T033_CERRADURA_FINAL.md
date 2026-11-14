# T-033: cerradura final — estado de prueba

Fecha: 2026-11-01. Cierre de la ronda T-033 sobre `build/` normal con manifiestos firmados.

## Objetivo

Verificar que un `exec` del líder no puede reclamar su reclamación TLB/propiedad de trampolín después de retiro, y que el límite por vida útil evite reclamos post-retiro y contenciones de marcos reasignados, incluido el caso en que `execve` falla y el callente conserva la propiedad del trampolín para que la CPU final libere marcos y pico de sincronización. Evitar corrupto del líder y huir de la tierra (no hacer que la CPU final reclame suyo).

## Estado: cerradura completa

### Build normal con manifiestos firmados

`python3 scripts/build.py --no-run --no-iso --no-vm` **PASS** (RC=0). El flujo normal ahora genera:

- `build/packages/MANIFEST.sha256`: SHA-256 de los 9 `.pkg`, `index.txt` y el hash del kernel (`../kernel.bin`), firmado RSA-2048 SHA-256 por `Portix Repo CA`.
- `build/packages/MANIFEST.sha256.sig`: firma OpenSSL verifiable con la clave pública del certificado.
- `build/packages/crates/MANIFEST.sha256` y `.sig`: manifiesto firmado para los 2 `.crate` y su `index.txt`.

Verificación criptográfica: `openssl dgst -sha256 -verify ca.pub -signature ... MANIFEST.sha256` → **Verified OK** para ambos manifiestos.

Congruencia:
- `manifest_ok = True` (todas las entradas coinciden con los archivos reales).
- `kernel_in_manifest = True` (hash `efec4e01...` presente).
- `index_lines_in_manifest_ok = True` (cada línea de `index.txt` aparece en el manifiesto con `.pkg`).

### Imagen normal

`build/dist/portix.img` restaurada a la normal preservada (hash `f4114f66...`). Sin marcadores T033 en `build/kernel.bin` ni en `build/dist/portix.img` (verificación por chunks).

### Sondas QEMU positivas sobre build final con manifiestos

Sobre `build/dist/portix.img` normal (RC=0 total):

- **exec líder SMP**: PASS (descarga fixture, exec con retiro de espacio antiguo, imagen nueva y salida 0).
- **exec secundario SMP**: PASS.
- **rollback E2BIG**: PASS (tres errores, imagen antigua viva y salida 0).
- **TLB reclamation**: PASS (MADV_DONTNEED + MAP_FIXED, dirigido).

### Controles host

- exit contract: **4/4 PASS**.
- exec frame: **8/8 PASS**.
- exec rollback: **4/4 PASS**.
- exec owner: **4/4 PASS**.
- TLB reclamation: **42/42 PASS**.

### Sondas dirigidas sobre build instrumentado (previo)

Todas PASS (RC=0): owner, cancel, clone-owner, timeout, dispatch-retire, leader-dispatch, leader-close, cpu-fault, tlb-no-ack (2/2 immediate/batch, panic garantizado), exit-contract-negative (panic antes del desmontaje).

## Evidencia

- Build con manifiestos: `docs/evidencias/t033-lifecycle/build-final-with-manifest.log`.
- Sondas QEMU finales: `docs/evidencias/t033-lifecycle/qemu-*-final.log`.
- Clave pública del certificado: `docs/evidencias/t033-lifecycle/ca.pub`.
- Logs y seriales previos: `docs/evidencias/t033-lifecycle/`.

## Implementación

- `scripts/build.py`: paso nuevo después de la sección PKI genera `MANIFEST.sha256` firmados para `build/packages` y `build/packages/crates`, incluyendo el hash del kernel. No altera el flujo normal ni el kernel.
- Fixtures T033: `scripts/sondas/t033_exec_lifecycle.rs`, `scripts/sondas/t033_tlb_reclaim.rs`, `scripts/sondas/t033_tlb_no_ack.rs`.
- Runners QEMU: `scripts/sonda_t033_*.py`.

## Límites

- Las sondas dirigidas sobre build instrumentado requieren el hook `portix_tlb_fault_test` (test-only); no están en el build normal de producción.
- Los tests host verifican políticas booleanas sobre valores, no el estado real de una CPU.
- No se cubren todos los interleavings, señales externas, OOM, ptrace, Ring0 ni hardware físico.
- T-033 sigue abierto; no se atribuye causa al timeout histórico de Java.
