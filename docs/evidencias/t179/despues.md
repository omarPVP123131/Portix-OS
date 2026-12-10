# T-179 · salida DESPUÉS del arreglo

Mismo núcleo con el arreglo. `headless_runner.py --solo conformance` con dos CPU (`-smp 2`), 2026-11-28.
Resumen: TOTAL: 2445 | PASSED: 2443 | FAILED: 2 (T-001 y L2b, que `--solo` no puede cumplir; ver `antes.md`)

```
[T4969-SONDA] stat de la ruta mapeada=0 (esperado 0); bytes distintos: pagina 1=0 paginas 0 y 2=0; rellenos aplazados en intentos: 1
[TEST 4969] mmap de fichero rellenado desde un intento sin cerrojo: la pagina trae el fichero y el stat de la ruta que contiene da 0
```

El relleno de la página 1 vuelve a fallar dentro del intento, como antes («rellenos aplazados: 1»). La diferencia es lo que pasa después:

- `rellenar_desde_fichero` (`kernel/src/mem/vmas.rs`) devuelve `Relleno::Fallido` cuando la lectura se queda corta antes del fin del fichero.
- Dentro de un intento lo cuenta en `rellenos_aplazados` y deja el intento abortado. Con el cerrojo grande en la mano es un error real de lectura: lo cuenta en `rellenos_fallidos` y escribe una línea `[VMA] relleno incompleto` en la serie.
- `materializar_perezosa` (`kernel/src/mem/paging.rs`) devuelve el marco y **no mapea la página**:
  - en un intento, la syscall se repite con el cerrojo grande y el relleno lee el bloque del disco;
  - desde un `#PF` con el cerrojo, el fallo acaba en señal;
  - desde la validación de un puntero, en EFAULT.

  Nunca queda una página a cero en lugar de datos del fichero.

Para poder vaciar las cachés en la prueba, `/proc/sys/vm/drop_caches` existe ahora como en Linux:
- escribir 1, 2 o 3 descarta la caché de bloques y la de rutas de cada sistema montado (lo sucio no se toca);
- solo root lo escribe; otro valor da EINVAL.

`/proc/smp` publica los dos contadores nuevos en la línea `mmap_fichero_perezoso:`, y la sonda gráfica los escribe tras compilar Qt6.

Registros: `notas/t179/evidencia/` (`log_t179_antes.txt`, `log_t179_despues.txt` y las líneas de la serie de cada ejecución) y `notas/t179/arreglo.diff`.

CI: **3126/3126/0** en la run 48475060917 (`8c2b18e`).
