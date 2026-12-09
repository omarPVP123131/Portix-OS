# T-106 · DESPUÉS de la revisión

Mismo árbol con los arreglos, 2026-11-28.

## Arreglos

- **`test_ui`:**
  - `run_interactive_verification` devuelve `Err(n)` con el primer paso que falla; los 15 pasos tienen nombre en `PASOS_UI` (`kernel/src/ui/window/verification.rs`).
  - La consola imprime cada línea solo si pasaron sus pasos (`if ok(n)`). Si algo falla, añade `[FAIL] … paso n (nombre)` (`kernel/src/console/terminal/commands/mod.rs`).
  - El runner lanza `test_ui` una vez y lee las doce líneas de esa salida. Siguen siendo 12 resultados, con las mismas etiquetas.
  - Sale «escritorios virtuales 1-4» y entra «Apagar: pide confirmacion» (paso 11).
- **`scripts/prueba_t015.sh`:** cuenta las vueltas con otro dato y los `mkfifo` fallidos. Da `[T015-FIFO-PASS]` solo con 0 fallos y N vueltas; si no, `[T015-FIFO-FAIL]` y código 1.
- **T008:** los seis `T008-n: ok` se leen desde `idx_t008_run`, tomado justo antes de `run /usr/local/t008`.
- **T1b:** `check_pattern("123 T1b bucle")`, +1 comprobación. El total esperado pasa de 3123 a **3124** (`scripts/agregar_trozos.py`).
- **Control:**
  - La sección `rotulos_runner` de `scripts/auditoria/banners.json` lleva las 65 comprobaciones con su clase y los 31 emisores con su guarda.
  - `test_sin_banners_falsos.RotulosDelRunner` las hace cumplir: 2 pruebas y 4 controles negativos.

## El control, después

```
$ cd scripts && python3 -m unittest test_sin_banners_falsos
Ran 12 tests
OK
```

## `prueba_t015.sh` en el anfitrión, después

Mismo montaje que en `antes.md`. Sin sabotaje sigue dando PASS; con el dato saboteado o sin `mkfifo` da FAIL y sale con 1:

```
== despues sabotaje=0 rc=0
[T015-FIFO-STATS] vueltas=3 fallos=0
[T015-FIFO-PASS] el paso FIFO de T-001 completo 3 veces seguidas
== despues sabotaje=1 rc=1
[T015-FIFO] i=1 DATO DISTINTO leido='otro-dato'
[T015-FIFO] i=2 DATO DISTINTO leido='otro-dato'
[T015-FIFO] i=3 DATO DISTINTO leido='otro-dato'
[T015-FIFO-STATS] vueltas=3 fallos=3
[T015-FIFO-FAIL] 3 de 3 vueltas fallaron
== despues mkfifo-saboteado rc=1
[T015-FIFO] i=1 mkfifo FALLO
[T015-FIFO] i=2 mkfifo FALLO
[T015-FIFO-STATS] vueltas=2 fallos=2
[T015-FIFO-FAIL] 2 de 2 vueltas fallaron
```

## La salida de `test_ui` en Portix (trozo lenguajes, serie)

```
  [OK] UI Window Compositor & User Interaction: 100% PASS
  - Menu Portix: se abre desde las dos barras y lanza Calculadora, Monitor y Consola de recuperacion OK
  - Calculadora: Evaluacion aritmetica interactiva (7*6=42, +8=50, clics; division por 0 avisa) OK
  - Monitor: Conmutacion de 4 pestanas (CPU, Memoria, Procesos, Red) por teclado y clic OK
  - Consola de recuperacion: teclado, uptime, ps y free con datos reales OK
  - Compositor: Arrastre de ventanas y orden Z, redimension, minimizar desde la barra y cerrar OK
  - Archivos: carpeta personal, lugares, Subir y Atras OK
  - Editor: escritura, salto de linea y borrado en memoria OK
  - Datos reales: tabla de procesos, estado de red y reloj del RTC OK
  - Apagar: pide confirmacion antes de apagar OK
  - Pipelines: Tuberias y filtros interactivos (cat | grep) OK
  - Redireccion: Escritura y persistencia VFS (>) OK
  - VFS: Montaje de particiones Ext2 y Page Cache OK
[T015-FIFO-STATS] vueltas=10 fallos=0
[T015-FIFO-PASS] el paso FIFO de T-001 completo 10 veces seguidas
```

## Tanda (mismo árbol)

| Tanda | Resultado |
|---|---|
| trozo lenguajes (`test_ui`, nasm, T-015/T-028, build limpio) | 127/127 (el mismo número que antes) |
| trozo ecosistema (T1b e incluye POSIX) | 2659/2659 (+1, el bucle de T1b) |
| trozo base | 178/178 |
| trozo ring3 | 162/162 |
| sonda del depurador (`dbg_probe.py`) | PASS |
| arranque ISO e IMG, BIOS y UEFI (`ci_arranque.py`) | PASS |
| pruebas unitarias que leen el runner, `banners.json` o `agregar_trozos` (10 módulos) | 76 OK, 1 omitida |
| `check_repo.py` | PASS |

## Hallazgo, fuera del runner

`pkg` da OK aunque no pueda escribir su base de datos:
- `apk::eliminar` ignora el error al reescribir `/var/pkg/apk/installed` y al borrar la lista de ficheros, e imprime `[APK-OK]`.
- La instalación de apk y deb ignora el error de `files/<paquete>`, y la de `/bin/cc` y `/bin/cargo` el suyo.

La comprobación del runner no depende de eso: mira el efecto (`tcc -v` deja de encontrar `libtcc.so`). Registrado como T-177 (etapa 0, P3); no se toca aquí.

CI: **3124/3124/0** en la run 48199322597 (`d2037ee`).
