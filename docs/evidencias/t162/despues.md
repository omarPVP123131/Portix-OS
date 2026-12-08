# T-162 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-162 sobre `fa92168`; `headless_runner.py --solo posix`, 2026-11-28.
Resumen: TOTAL: 2432 | PASSED: 2430 | FAILED: 2 (T-001 y L2b, que con `--solo posix` siempre fallan, como en [`antes.md`](antes.md)).

Con el mismo núcleo, y con `test_posix` todavía sin el `kill(1, 9)` de la sonda 4953 (se añadió después, para cubrir al pie de la letra el criterio de RFC-0025):

| Ejecución | Resultado |
|---|---|
| trozo ecosistema | 2647/2647/0 |
| trozo base | 178/178/0 |
| trozo ring3 | 162/162/0 |
| `dbg_probe.py` | 64/64 |
| `ci_arranque.py` | 4/4 (img y iso, BIOS y UEFI) |

- **Antes del arreglo:** `kill(1, 9)` desde un uid 1001 daba 0, como `kill(1, URG)`: `sys_kill` no miraba credenciales.
- **Las ocho sethostname movidas:** la 329, la 330, la 331 y de la 2262 a la 2266 fallaron en la primera ejecución después del arreglo porque estaban donde `test_posix` ya es uid 1001. Pasan a la zona de root y quedan como siguen.
- **La 4948:** en esa misma ejecución falló una vez con `root_peek=-3` (ESRCH con el objetivo vivo, por el `try_lock` de `get_process_cr3`; registrado como T-167). Pasó en las tres ejecuciones siguientes sin cambios.

```
[T4953-SONDA] uid=1001 kill(R,URG)=-1 kill(R,0)=-1 tgkill=-1 rt_sigqueueinfo=-1 rt_tgsigqueueinfo=-1 pidfd(URG)=-1 pidfd(0)=-1 kill(1,0)=-1 kill(1,URG)=-1 kill(1,KILL)=-1 kill(R2 otra sesion,CONT)=-1 kill(R misma sesion,CONT)=0 kill(O propio,URG)=0 kill(R,KILL)=-1
[TEST 4953] kill con la regla de Linux: como uid 1001, las cinco vias de envio a un proceso de root dan EPERM (tambien la senal 0 y kill(1, 9)); SIGCONT solo dentro de la sesion; a un proceso propio, si
[T4954-SONDA] uid=1001 kill(-1,URG)=0 pendiente_en_la_sonda=0 kill(-pgid de R2,URG)=-1
[TEST 4954] kill(-1) como uid 1001 solo alcanza a los procesos propios (ni a los de root ni a si mismo) y al grupo de otro da EPERM
[TEST 4955] el pid 1 no se detiene ni muere por una senal sin manejador, tampoco enviada por root: SIGSTOP, SIGTERM y SIGKILL dan 0 y se descartan sin quedar en cola
[T4956-SONDA] uid=1001 sethostname(intruso)=-1 sethostname(80 bytes)=-1
[TEST 4956] sethostname es de root: como uid 1001 da EPERM (tambien con un nombre demasiado largo) y el nombre no cambia; root sigue pudiendo
[TEST 329] sethostname('portix-srv') updated nodename in uname struct
[TEST 330] sethostname restored original hostname 'portix-box'
[TEST 331] sethostname exceeding 64 bytes rejected with -EINVAL (-22)
[TEST 2262] sys_sethostname valid allocation verified
[TEST 2263] sys_gethostname query verified
[TEST 2264] sys_sethostname zero length returns -EINVAL verified
[TEST 2265] sys_sethostname excessive length returns -EINVAL verified
[TEST 2266] sys_sethostname null pointer returns -EFAULT verified
```
