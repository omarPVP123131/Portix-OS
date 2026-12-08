# T-159 · salida DESPUÉS del arreglo

Núcleo con `syscall/acceso_proceso.rs` (base `e4fd4b3`); trozo ecosistema, 2026-11-28.
Resumen del trozo: TOTAL: 2641 | PASSED: 2641 | FAILED: 0

```
[T4948-SONDA] uid=1001 victima root=[-1, -1, -1, -1, -1, -1, -1] victima 1001=[-1, -1, -1, -1, -1, -1, -1] autorizada: peek=0 regs=0 hijo: attach=0 peek=0 poke=0 peek2=0 getregs=0 setregs=0 cont=0 kill=0 pidfd_getfd: root=-1 1001=-1 hijo=10 kcmp: root=-1 1001=1 hijo=1
[TEST 4948] ptrace con credenciales: uid 1001 recibe EPERM en ATTACH, PEEK, POKE, GETREGS, SETREGS, CONT y KILL sobre un proceso de root y sobre uno propio que no desciende de el; su hijo y quien lo autoriza con PR_SET_PTRACER siguen depurables; root tambien
[TEST 4949] pidfd_getfd y kcmp con credenciales: pidfd_getfd sobre un proceso de root o ajeno da EPERM y sobre el hijo propio funciona; kcmp da EPERM con root y 1 con el mismo uid
[TEST 2966] ptrace_traceme: el hijo se declara trazable por su padre con 0 y un segundo TRACEME da EPERM
[TEST 2973] ptrace_cont: el hijo enganchado sigue con 0; sobre el pid 1, EPERM
```

Los demás trozos con este núcleo: base 178/178, ring3 162/162. Sonda del depurador
(`scripts/dbg_probe.py`): 64/64, `[DBG-PROBE-PASS]` (`dbg` usa `TRACEME` y `POKE` sobre su hijo).

## Ajustes de la prueba durante el arreglo

La primera ejecución con el arreglo se colgó en TEST 4948 (la sonda esperaba para siempre a
su propio hijo). La causa estaba en la prueba, no en el núcleo:

- La sonda bajaba de uid con `setuid(1001)`. El `setuid` nativo de Portix cambia el uid real
  y el efectivo, pero deja el **guardado** en 0. La regla de `ptrace` compara el uid del
  llamador con los tres del objetivo, así que la sonda no podía trazar ni a su propio hijo
  (que hereda el guardado 0); su `PTRACE_KILL` daba `EPERM` y el `waitpid` no volvía.
  Ahora la sonda y las víctimas de uid 1001 usan `setresuid(1001, 1001, 1001)`, como el
  resto de `test_posix`. Antes del arreglo la prueba falla igual (no había comprobación).
- El hijo de la sonda se detiene con `SIGSTOP` y la sonda lo recoge con
  `waitpid(WUNTRACED)` antes de leer y escribir sus registros, como un depurador.
- Las víctimas salen al leer fin de fichero, para no quedar girando si el padre cierra
  la tubería sin matarlas.

Hallazgo para el usuario: el `setuid` nativo (44) no cambia el uid guardado cuando lo llama
root. Linux cambia los tres; T-152 trata la misma llamada en la capa de Linux (105).
