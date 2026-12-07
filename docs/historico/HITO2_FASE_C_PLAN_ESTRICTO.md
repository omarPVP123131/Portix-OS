# Plan estricto — Hito 2 / Fase C (para no volver a perder código)

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Estado final (2026-11-28): Hito 2 CERRADO en v2.0.0.** Sonda
> `scripts/sonda_ecosistema_gui_linux.py` 8/8 y recertificación 3860/3860.
> Este documento conserva el registro de trabajo del hito; las menciones a
> pasos «en curso» o pendientes describen el estado de su fecha.

## Regla que originó este plan

El 2026-11-19 el sandbox se reinició por completo: se perdieron el toolchain,
todas las imágenes (`sdk3_test.img`, kernel construido) y **tres parches del
núcleo que no estaban commiteados** (relectura de futex bajo cerrojo, `EINTR` en
`waitpid`, vigilante de esperas sin plazo). El repositorio quedó en `999667f`.
Motivo raíz: trabajo sin commitear + artefactos grandes dentro del workspace.

## Reglas permanentes

1. **El código vive en el workspace, nunca en `/tmp` ni en parches sueltos.**
   Nada de `/tmp/algo.rs` como fuente de verdad. `/tmp` es sólo para artefactos
   desechables (volcados, logs de una corrida).
2. **Commit por cada cambio lógico**, en cuanto compila. Mensaje en español,
   una línea. Nunca acumular dos arreglos sin commitear.
3. **Push inmediato a Drive** de: (a) el bundle de git (`*.bundle`), (b) los
   ficheros de código tocados, (c) el informe de estado. Las imágenes NO van a
   Drive: van a `/tmp` (el usuario lo pidió así) y, si hay que conservarlas, se
   guardan comprimidas fuera del workspace.
4. **Nada pesado dentro del workspace**: imágenes, `build/dist`, `kernel/target`
   y `cache-pkgs` se regeneran; el workspace es sólo código + documentos.
   (Ya se observó que un exceso de tamaño provoca la pérdida de `.git`, `build/`
   y el toolchain entre mensajes.)
5. **Toolchain fuera del workspace**: `/opt/devtools` (rustup, cargo, nasm,
   QEMU). Se reinstala con `entorno.sh` cuando falte.
6. **Nunca declarar PASS sin ejecución real.** Los diagnósticos se documentan
   como diagnósticos y las corridas parciales no certifican nada.
7. **Antes de cerrar un turno**: `git status` limpio o con cambios explícitamente
   anotados en el informe, bundle subido y `ESTADO.md` actualizado.

## Fases

### Fase 0 — Entorno reproducible (hecho)
- `sudo apt-get install nasm qemu-system-x86 mtools dosfstools xorriso`.
- Rust nightly en `/opt/devtools` (`entorno.sh`).
- Verificación: `scripts/build.py --no-iso --no-vm --no-run` produce
  `build/kernel.bin` y converge stage2 con «payload verificado».

### Fase 1 — Reintegrar los tres arreglos perdidos (en curso)
Reaplicados sobre `999667f`, cada uno en su commit, verificando que compila:
1. `futex.rs`: relectura de la palabra **bajo el cerrojo de la tabla** en
   `preparar_espera` (`-EAGAIN` si cambió) — cierra la ventana de despertar
   perdido entre leer y quedar `Blocked`.
2. `syscall/mod.rs`: tras fijar `Blocked`, consultar y consumir el aviso
   (`fue_despertado`) devolviendo 0.
3. `syscall/mod.rs`: `waitpid` devuelve `-EINTR` si hay señal entregable.
4. `futex.rs` + `scheduler.rs`: vigilante `destrabar_sin_plazo` (400 ticks) que
   retira al esperador sin plazo y lo reanuda (`Ready`, `sleep_until = 0`),
   llamado desde `wake_blocked` **fuera** del cerrojo de procesos.
5. `arch/smp.rs`: diagnósticos `[TLB-ICR-FAIL]` / `[TLB-ACK-FAIL]`.
- Criterio: cada punto compila, `git diff --check` limpio, `kernel.bin` cabe en
  el hueco de 6,696 sectores (3,428,352 B) y hay commit.

### Fase 2 — Reproducción mínima de hilos en el invitado
- `build/packages/pth_test.c` + `pth_run.sh`: seis casos (create+join, mutex,
  condvar, fork+waitpid, fork+waitpid con SIGCHLD, condvar bidireccional),
  cada uno bajo `busybox timeout 20` para que un cuelgue no arrastre al resto.
- Criterio: los seis casos terminan con `rc=0` → el núcleo está bien y el
  problema es la secuencia de CMake. Si alguno cuelga → el fallo es del núcleo y
  ese caso aislado es el banco de pruebas.

### Fase 3 — Cerrar el cuelgue de `cmake -E cmake_autogen`
- Con el banco de la fase 2, corregir hasta que `[STEP 1] rc=0` aparezca y
  `[DIAG] pasos completados` cierre el guion.
- Evidencia por QMP (`memsave` + anillo de futex en `.bss`) sólo mientras se
  depura; **retirar la instrumentación antes del commit final**.

### Fase 4 — Restaurar el resumen completo y ajustar el tamaño
- `subsystem_suite.rs` con el texto completo (ya restaurado).
- Criterio: `kernel.bin` ≤ 3,428,352 B con margen positivo y stage2 convergido.

### Fase 5 — Suite host 503 y regresiones
- `python3 scripts/headless_runner.py --img <imagen>` (suite completa).
- Registrar PASS/FAIL por prueba; ninguna certificación sin verde real.

## Lo aprendido en esta ejecución (2026-11-19, segunda reanudación)

Reglas nuevas, ganadas a base de perder tiempo:

1. **Nunca matar QEMU.** Matarlo mientras el invitado escribe deja la imagen
   incoherente y ya no arranca. La sonda atiende `SIGUSR1` y cierra con
   `close()`; dentro del invitado se hace `sync` antes.
2. **Una sola sesión por diagnóstico.** Instalar el SDK, configurar y ejecutar
   deben ir en la misma pasada: la copia de trabajo vive en `build/dist/pruebas/run`
   y se borra al cerrar; lo que se instala no sobrevive a un `pkill`.
3. **El puerto 18443 no se libera** si queda un proceso abandonado: comprobar
   `pgrep -af "qemu-system|diag_"` antes de lanzar.
4. **Nada de `-p` con el `mkdir` del invitado**: crea un directorio llamado `-p`.
5. **`/tmp` del invitado no admite `mkdir`**: los proyectos van en `/root`.
6. **Binarios de prueba estáticos desde el anfitrión**, servidos por HTTP: evita
   instalar un compilador para diagnosticar.
7. **La ranura manda**: cada `write_str` de diagnóstico cuesta ~48 B de ranura;
   antes de añadir trazas, comprobar el margen (hoy 1,432 B).
8. **Bundle y Drive después de cada commit** (el sandbox se reinició dos veces
   en esta sesión; el repositorio se recuperó porque todo estaba commiteado).

## Estado de artefactos

| Artefacto | Dónde vive | Se versiona |
|---|---|---|
| Código del núcleo | `portix-os/` (workspace) | sí, en commits |
| Bundle de git | Drive | sí |
| Informes de estado | `ESTADO.md` + Drive | sí |
| `kernel.bin`, imágenes de test | `/tmp` o `build/` (regenerables) | no |
| Volcados de depuración | `/tmp` | no |
