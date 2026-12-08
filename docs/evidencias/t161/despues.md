# T-161 · salida DESPUÉS del arreglo

Núcleo con el arreglo de T-161 sobre `9421259`; trozo ecosistema, 2026-11-28.
Resumen del trozo: TOTAL: 2643 | PASSED: 2643 | FAILED: 0

```
[TEST 2977] dynamic ramfs mount to /mnt verified
[TEST 2980] unmount syscall (sys_umount2, syscall 166) execution verified
[TEST 2982] root mount protection (-ebusy on '/') verified
[TEST 2984] unsupported filesystem type (ntfs) rejected with -ENODEV (-19)
[T4951-SONDA] uid=1001 mount=-1 umount2=-1 umount2(/)=-1 mount(tipo inventado)=-1
[TEST 4951] montar es de root: como uid 1001, mount y umount2 (tambien sobre /) dan EPERM y /proc/mounts no cambia
[TEST 4952] tipo de sistema de ficheros desconocido: ENODEV (tambien el vacio), sin tipo EINVAL, la tabla no cambia; tmpfs sigue montando
```

Antes: [`antes.md`](antes.md).
