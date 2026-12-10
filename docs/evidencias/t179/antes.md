# T-179 · salida ANTES del arreglo

Núcleo de `adba9a7` sin el arreglo (el relleno fallido se seguía mapeando a cero), con `/proc/sys/vm/drop_caches` y la prueba nueva de `test_posix` (TEST 4969). `headless_runner.py --solo conformance` con dos CPU (`-smp 2`), 2026-11-28.
Resumen: TOTAL: 2445 | PASSED: 2442 | FAILED: 3

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo` no ejecuta.

Lo que muestra la prueba:

- Un hijo recién creado (proceso sin hilos, root) escribe `/t4969.dat` en la raíz ext2: 3 páginas, con su propia ruta al principio de la segunda. Lo lleva al disco (`sync`) y vacía las cachés (`drop_caches` = 3).
- Lo mapea privado y de solo lectura sin tocarlo, y hace `stat(2)` por la ABI de Linux con la ruta **dentro** de la página 1.
- `stat` devuelve **-2 (ENOENT)**. La página 1 queda a cero: 4095 de sus 4096 bytes no coinciden con el fichero (solo el NUL del final de la ruta). Las páginas 0 y 2, que se rellenan después por el `#PF` normal, están bien.

```
[T4969-SONDA] stat de la ruta mapeada=-2 (esperado 0); bytes distintos: pagina 1=4095 paginas 0 y 2=0; rellenos aplazados en intentos: 1
[TEST 4969] FAIL: fallos_sonda=0x6 (bits: 0 sin montaje, 1 el stat de la ruta mapeada fallo, 2 la pagina de la ruta no trae el fichero, 3 las otras paginas no traen el fichero)
```

## La causa

`stat`, `lstat`, `newfstatat`, `statx`, `open`/`openat` de solo lectura, `read` de ficheros y `close` se intentan primero **sin el cerrojo grande** (un «intento»). Lo que tendría que esperar no espera: ext2 no va al disco y aborta el intento con EIO, y la syscall se repite entera con el cerrojo.

La ruta de la syscall se copia con `copy_cstr_from_user`, que valida cada página con `is_user_range_safe`. Esa validación materializa la página perezosa llamando a `materializar_perezosa` directamente, sin pasar por el `#PF` (que sí toma el cerrojo). Si la página es de un `mmap` de fichero y su bloque no está en la caché de ext2:

1. `rellenar_desde_fichero` (`kernel/src/mem/vmas.rs`) lee del VFS; ext2 aborta el intento y devuelve EIO.
2. El error se ignoraba (`Ok(0) | Err(()) => break`) y **la página a cero se mapeaba igual**.
3. La syscall repetida con el cerrojo encuentra la página ya presente y lee ceros: la ruta es la cadena vacía. La página queda así para siempre en ese proceso (y en sus hijos de `fork`).

## Cómo se encontró (T-109)

En la sonda del ecosistema gráfico de la CI, el hijo de `uv_spawn` con el que AutoMoc lanza `g++ -dM -E` moría con 127 antes de `execve`, y CMake escribía «libuv process spawn failed: » con el texto del error vacío. La TEST 4968 de T-178 no lo cambió.

- **Sonda `00359c5` (run 48431441080):** falla el primer `cmake --build`; el segundo, con el trazador de llamadas encendido, pasa entero, y las seis variantes de AutoMoc a mano también. Parecía depender del primer arranque «en frío». En realidad, encender el trazador desactiva los intentos (`try_bkl_free_syscall`), y en la segunda vuelta los bloques ya estaban en la caché.
- **Sonda `d997a25` (run 48434569265):** con un contador de rellenos incompletos en `/proc/smp` y una línea por serie, salen páginas de bibliotecas que no se pudieron leer: `libuv.so.1` (offset 0x28000), `libc.so.6` (0x1AD000, dos veces), `libapparmor.so.1` (0xD000). Todas con EIO de ext2 y ninguna línea `[EXT2]` de error de disco. Antes de la de `libuv`, la serie muestra `[VFS] MODO DEGRADADO: ninguna raiz montada sirve ''`: una ruta vacía.
- **Sonda `adba9a7` (run 48438508835):** con la línea del último EIO de ext2 y el estado del cerrojo, los cinco rellenos fallidos dicen lo mismo: `eio_linea` = el aborto del intento en `leer_bloque`, `intento=2` (abortado), `dueno_bkl=0` (nadie tiene el cerrojo grande), `soy_dueno=0`. Repetir la lectura enseguida funciona.

Encaja con todo lo visto:
- En el hijo de `uv_spawn`, libuv abre `"/dev/null"` (CMake pide `UV_IGNORE` para la entrada estándar). La cadena vive en `.rodata` de `libuv.so.1`; con esa página a cero, `open("")` da ENOENT y el hijo sale con 127 antes de `execve`.
- Los textos de `uv_strerror` del padre viven en la misma página: de ahí el mensaje vacío.
- Dependía del momento: hacía falta que la primera lectura de esa página llegara por una syscall intentada, y con el bloque fuera de la caché. En las sondas `d997a25` y `adba9a7` el primer build ya corría con el trazador encendido (sin intentos) y Qt6 compiló; los rellenos fallidos cayeron en otros procesos (la configuración de CMake, `meson`, `dbus-daemon`).

Registros completos: `notas/t109/art6/` (00359c5), `notas/t109/art7/` (d997a25) y `notas/t109/art8/` (adba9a7), y `notas/t179/evidencia/`.
