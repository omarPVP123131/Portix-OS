# T-033: restauración de IF en la espera pospublicación de exec

## Hallazgo estático

La rama de `sys_execve` que espera a que otra CPU abandone el CR3 antiguo ejecutaba `sti` y retomaba el BKL sin restaurar el IF de entrada. `bkl::tomar` conserva el IF con el que se invoca: no corrige esa asimetría. La espera temporal podía dejar IF=1 para el resto del syscall aunque hubiera entrado con IF=0.

Esto es una diferencia verificable en el código, no una corrupción reproducida ni una explicación del timeout histórico Java. No se demuestra aquí que IF=1 por sí mismo permita preempción del contexto kernel: el scheduler distingue contexto kernel y su permiso explícito de preempción.

## Cambio limitado

Sólo en la barrera pospublicación de exec:

1. Capturar RFLAGS antes de soltar BKL.
2. Soltar BKL y habilitar IRQ durante la espera acotada, sin cambiar su condición ni timeout.
3. Si IF estaba cerrado, ejecutar `cli` al terminar la espera, tanto por éxito como por timeout.
4. Retomar BKL y revalidar si otra CPU conserva el CR3; mantener la retención del mm y pila ante timeout.

El caso de IF inicialmente abierto permanece abierto. La adquisición del BKL puede abrir IRQ temporalmente si contiende, pero restaura su estado de entrada al adquirirlo. No se cambió el IF=1 del frame de retorno a usuario, que es un contrato distinto.

No se modificaron la publicación del mm, el propietario de exec, la reclamación ni las rutas de señales. No se centralizaron esperas ni se extendió el cambio a otros subsistemas.

## Primera ronda: controles estructurales

- 26/26 controles estructurales PASS, incluidos dos controles nuevos sobre orden de restauración y contrato BKL.
- Control negativo en memoria: la comprobación nueva rechaza la rama anterior sin captura/restauración de IF; no altera el archivo del workspace.
- Fuentes y logs conservados en `docs/evidencias/t033-lifecycle/fuentes-exec-if/`, `estructura-exec-if.log` y `exec-if-negative-control.log`.
- **No se compiló esta modificación ni se ejecutó QEMU en esta ronda.** Los controles inspeccionan texto: no ejecutan instrucciones privilegiadas ni prueban entrega real de IPI, timeout o contención BKL.
- Las imágenes existentes son las normales de la ronda clone-owner y **no contienen esta corrección**. Los resultados de ejecución previos no validan este cambio nuevo.

## Continuación: build y regresiones SMP dirigidas

La validación pendiente de compilación y regresión normal se completó en una segunda ronda:

- Entorno restaurado con `scripts/entorno.sh` (exit 0).
- Build normal BIOS/UEFI: `python3 scripts/build.py --no-run --no-vm --no-iso`, exit 0. Generación de imágenes no equivale a una prueba de arranque UEFI; estas sondas usan QEMU BIOS.
- Fixture recompilado con Rust edición 2021 y CRT estático, exit 0.
- QEMU SMP exec de líder y de secundario: **2/2 PASS**, nueva imagen, exec consecutivo del fixture y salida 0.
- 26/26 controles estructurales conservados PASS.
- ELF normal sin los símbolos de hooks inspeccionados. `build/kernel.bin` es binario raw: la comprobación de símbolos se hizo sobre `kernel/target/x86_64-portix/release/kernel`.
- Hashes de imagen, kernel raw y fixture registrados y verificados en `SHA256SUMS-exec-if-normal`. Las sondas no alteraron esos archivos.

**Estado vigente:** `build/dist/portix.img` y `build/kernel.bin` contienen ahora la corrección de IF, en build normal sin inyección. Las advertencias anteriores de imagen vieja/sin build describen la primera ronda, no este estado final.

**Límite de cobertura:** estas dos sondas son regresiones normales. No instrumentan IF ni prueban que se ejecutara la espera pospublicación. No se inyectó timeout en esta ronda. No se presenta su PASS como validación dinámica de ambas ramas de IF o del timeout; eso requeriría instrumentación dirigida.

Logs nuevos: `build-exec-if-normal.log`, `exec-if-{leader,secondary}-normal-{result,serial}.log`, `exec-if-normal-no-hooks.log` y `exec-if-validation.json`, dentro de `docs/evidencias/t033-lifecycle/`.

T-033 sigue abierto. Sin Java, suites globales, T-046, Stage 2 ni hardware físico. Causalidad Java no demostrada.


## Continuación: medición dirigida durante timeout pospublicación

Se reutilizó el hook 498 de la imagen de prueba (`portix_tlb_fault_test`) para mantener cierta la condición de retiro ocupado durante la espera. Se añadió, sólo bajo ese cfg y cuando se armó el hook, lectura de RFLAGS después de retomar BKL, comparación con IF guardado antes de la espera y comprobación de propiedad BKL. El runner ahora exige el marcador con valores IF coincidentes además de retención y salida correcta.

Resultados de esta ronda:

- Build de prueba: exit 0.
- Sonda `--timeout-test`: PASS, **`[T033-RETIRE-IF] before=0 after=0 bkl=1`**, retención del mm y pila, nueva imagen y salida 0.
- 27/27 controles estructurales PASS; runner compila con `py_compile`.
- Build normal final BIOS/UEFI: exit 0. Hooks inspeccionados ausentes del ELF y marcador de medición ausente del kernel raw.
- Regresiones normales QEMU SMP líder/secundario sobre esa build final: 2/2 PASS.
- Hashes separados para test y normal; fuentes `fuentes-exec-if-timeout/`; logs `exec-if-timeout-*`, `build-exec-if-timeout-{test,normal}.log` y resumen `exec-if-timeout-validation.json`.

Esta medición **sí acredita IF=0 al entrar/salir de la espera forzada por timeout y BKL recuperado**. Supera el límite de las regresiones normales anteriores únicamente para esa ruta. No prueba IF=1, salida de la espera por éxito, contención efectiva de BKL durante la readquisición, ni una CPU físicamente bloqueada: el hook fuerza el predicado ocupado, no un AP atascado. No prueba ausencia exhaustiva de fugas ni causalidad Java. No se alteró IF para fabricar el caso IF=1.

Estado final: imagen normal reconstruida, sin medición ni hooks. T-033 sigue abierto. No Java, suites globales, T-046, Stage 2 ni hardware físico.
