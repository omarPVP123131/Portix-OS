# T-160 · salida DESPUÉS del arreglo

Núcleo con `paging::escribir_forzado` (base `e4fd4b3`); trozo ecosistema, 2026-11-28.
`PTRACE_POKE` ya no usa `write_remote`: escribe en una copia privada del objetivo y el
padre conserva sus bytes, en la página de datos (COW) y en la de código.

```
[TEST 4950] POKE en una copia privada: tras un fork, el hijo ve el 0xCC en su pagina de datos COW y en su codigo de solo lectura; el padre conserva los dos bytes
```

Sonda del depurador (`scripts/dbg_probe.py`) con el arreglo: los puntos de parada de `dbg`
sobre el código siguen funcionando.

```
  SONDA DE DEPURACIÓN: 64/64 comprobaciones PASS
  [DBG-PROBE-PASS] cadena de depuración de Ring 3 verificada en runtime
```

## Hallazgo: `mprotect` sobre código heredado por `fork`

Una sonda temporal (retirada antes del commit) hizo en el hijo, tras `fork`,
`mprotect(página de código, PROT_READ|PROT_WRITE|PROT_EXEC)` y escribió un 0xCC:

```
[SONDA-MPROTECT] hijo status=0x0 byte del padre antes=0x50 despues=0xcc (si cambia, el hijo escribio en el codigo del padre)
```

El padre ve el byte que escribió el hijo: `mprotect` hace escribible el marco compartido
sin romper el COW. Es el mismo defecto que T-160 cerraba para `POKE`, por otra vía. No se
arregla aquí; queda para que el usuario decida su ticket.
