# T-162 · salida ANTES del arreglo

Núcleo de `fa92168` sin el arreglo, solo con las pruebas nuevas de `test_posix` y con `SigPnd`, `ShdPnd`, `SigBlk`, `SigIgn` y `SigCgt` añadidos a `/proc/<pid>/status` (infraestructura de prueba, formato de Linux). `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2432 | PASSED: 2426 | FAILED: 6

Los otros dos fallos (T-001 y L2b) son comprobaciones del cierre que leen ficheros escritos por secciones que `--solo posix` no ejecuta.

Lo que muestran las pruebas:

- **4953:** como uid 1001, las cinco vías dan 0 contra un proceso de root, y la víctima R murió por el SIGKILL (`R=-1`, sin informe).
- **4954:** `kill(-1)` llegó a los dos procesos de root (R y R2) y a la propia sonda.
- **4955:** el pid 1 acumula en cola SIGSTOP, SIGTERM y SIGKILL (`44100`, bits 18, 14 y 8). Antes de la prueba ya tenía SIGURG (`400000`, bit 22), enviada por el uid 1001 de la 4953.
  - Hoy `/bin/init` se crea bloqueado y no llega a ejecutarse (ticket nuevo): por eso sigue «S». En cuanto corriera, esas señales lo detendrían o lo matarían.
- **4956:** un uid 1001 cambió el nombre de la máquina.

```
[T4953-SONDA] uid=1001 kill(R,URG)=0 kill(R,0)=0 tgkill=0 rt_sigqueueinfo=0 rt_tgsigqueueinfo=0 pidfd(URG)=0 pidfd(0)=0 kill(1,0)=0 kill(1,URG)=0 kill(R2 otra sesion,CONT)=0 kill(R misma sesion,CONT)=0 kill(O propio,URG)=0 kill(R,KILL)=0
[TEST 4953] FAIL: fallos_sonda=0x13ff (bits: 0 kill URG, 1 kill 0, 2 tgkill, 3 rt_sigqueueinfo, 4 rt_tgsigqueueinfo, 5 pidfd URG, 6 pidfd 0, 7 kill(1,0), 8 kill(1,URG), 9 CONT otra sesion, 10 CONT misma sesion, 11 propio, 12 KILL) pendiente R=-1 R2=0 O=1 (se esperaba 0 0 1)
[T4954-SONDA] uid=1001 kill(-1,URG)=0 pendiente_en_la_sonda=1 kill(-pgid de R2,URG)=0
[TEST 4954] FAIL: fallos_sonda=0x6 (bits: 0 kill(-1) no dio 0, 1 se la envio a si misma, 2 grupo ajeno no dio EPERM) pendiente R=1 R2=1 O=1 (se esperaba 0 0 1)
[TEST 4955] FAIL: SigPnd antes=Some(400000) despues=Some(444100) (en cola de las tres: Some(44100), se esperaba 0) kill(1,SIGSTOP)=0 kill(1,SIGTERM)=0 kill(1,SIGKILL)=0 kill(1,0)=0 estado=S
[T4956-SONDA] uid=1001 sethostname(intruso)=0 sethostname(80 bytes)=-22
[TEST 4956] FAIL: fallos_sonda=3 (1 nombre corto, 2 nombre largo) nombre_igual=false root=0 restaurado=true
```
