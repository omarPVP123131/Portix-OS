# T-159 · salida ANTES del arreglo

Núcleo de `e4fd4b3` (sin cambios en el núcleo) con las pruebas nuevas de `test_posix`; trozo ecosistema, 2026-11-28.
Resumen del trozo: TOTAL: 2641 | PASSED: 2636 | FAILED: 5

```
[T4948-SONDA] uid=1001 victima root=[0, 0, 0, 0, 0, 0, 0] victima 1001=[0, 0, 0, 0, 0, 0, 0] autorizada: peek=0 regs=0 hijo: attach=0 peek=0 poke=0 peek2=0 getregs=0 setregs=0 cont=0 kill=0 pidfd_getfd: root=10 1001=10 hijo=10 kcmp: root=1 1001=1 hijo=1
[TEST 4948] FAIL: fallos_sonda=83 (1 victima root, 2 victima 1001, 4 hijo propio, 8 autorizada) prctl_fallos=2 (1 pid inexistente aceptado, 2 PR_SET_PTRACER rechazado) root_peek=0 valor=0x49481111
[TEST 4949] FAIL: fallos_sonda=83 (16 pidfd_getfd ajeno, 32 pidfd_getfd del hijo, 64 kcmp con root, 128 kcmp del mismo uid)
[TEST 2966] FAIL: traceme fallos_hijo=2 (1 el primero fallo, 2 el segundo no dio EPERM)
[TEST 2973] FAIL: attach=0 cont_hijo=0 cont_pid1=0 status=0x0
```
