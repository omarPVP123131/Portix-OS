# T-154 · salida DESPUÉS del cambio

El mismo comprobador que en [`antes.md`](antes.md), sobre el árbol con el cambio, 2026-11-28.

## El cambio

- **Etiqueta con dueño.** Cada mensaje es ahora `[TEST N] SIN-SUSTRATO (T-NNN): …`. Los lectores de la etiqueta la aceptan: la expresión de `headless_runner.py` y `detectar_tautologias_test_posix` de `build.py`.
- **Comprobador.** `scripts/verificar_sin_sustrato.py` corre en `check_repo.py`. Falla si a una línea le falta el ticket, si el ticket no existe o ya está Hecho, si dos líneas de la misma prueba citan tickets distintos, o si la tabla de `docs/PRUEBAS_PENDIENTES_TEST_POSIX.md` no da el mismo número. Lo prueba `scripts/test_verificar_sin_sustrato.py` con 7 casos.
- **Reparto** (decisiones del usuario del 2026-11-28, `notas/t154/decisiones.md`):
  - Las 461 que llaman a una syscall sin brazo van por familia:
    - a tickets que ya existían: IPC System V → T-101; `seccomp`/`landlock` → T-079; `ioperm`/`iopl` → T-139; `setdomainname` → T-168;
    - a ocho tickets nuevos, en espera, P3: T-195 `io_uring`, T-196 API de montaje, T-197 `fanotify` y *handles*, T-198 cuotas y FUSE, T-199 administración, T-200 eBPF y `perf_event_open` y T-202 llamadas sueltas, en RFC-0019 (etapa F); T-201 espacios de nombres y cgroups, en RFC-0010 (etapa E).
  - De las genéricas, las 109 que encajan en un ticket del plan lo llevan. Las 276 que ninguno recoge se borran de `test_posix` y sus 276 entradas de `headless_runner.py`. Las 15 que afirman algo que Portix tiene pasan a `PENDIENTE` (T-105), con el sustrato nombrado en el mensaje.
  - Las seis de `syslog` pasan a `PENDIENTE`.

## Salida

```
$ python3 scripts/verificar_sin_sustrato.py
[PASS] 570 pruebas SIN-SUSTRATO, todas con un ticket abierto
$ python3 -m unittest scripts.test_verificar_sin_sustrato
.......
Ran 7 tests
OK
```

Suite local con la imagen nueva (`headless_runner.py --solo http,posix`, dos CPU, 2026-11-28):

```
  TOTAL: 2505 | PASSED: 2503 | FAILED: 2
  PENDIENTES (no verificadas, fuera del computo): 2188
    desglose -> PENDIENTE: 1399, RESUMEN-DE-EPOCA: 219, SIN-SUSTRATO: 570
```

El total es el de T-191 con el mismo trozo (2505). Los dos fallos, T-001 y L2b, son los de siempre con `--solo`: comprobaciones del cierre que leen ficheros escritos por secciones que no se ejecutan. El desglose del runner coincide con la tabla del documento.

CI: **3143/3143/0** en la run 48935966266 (`913c2ef`).

| Etiqueta | Antes | Después |
|---|---|---|
| `SIN-SUSTRATO` | 867, sin dueño | 570, cada una con un ticket abierto |
| `PENDIENTE` (recuento del runner) | 1378 | 1399 (+21) |
| `RESUMEN-DE-EPOCA` | 219 | 219 |
| Fuera del cómputo | 2464 | 2188 (−276 retiradas) |
| Total certificado | 3143 | 3143 (ninguna contaba) |

| Ticket | Pruebas |
|---|---|
| T-006 | 3 |
| T-009 | 1 |
| T-075 | 3 |
| T-079 | 42 |
| T-101 | 99 |
| T-125 | 17 |
| T-130 | 31 |
| T-139 | 18 |
| T-155 | 1 |
| T-168 | 12 |
| T-184 | 3 |
| T-195 | 39 |
| T-196 | 32 |
| T-197 | 44 |
| T-198 | 21 |
| T-199 | 67 |
| T-200 | 30 |
| T-201 | 35 |
| T-202 | 72 |
| **Total con dueño** | **570** |

## Reparto prueba a prueba

«Llamada» es la syscall que nombra el motivo del mensaje; «—» indica una prueba genérica (solo un `println!`).

| TEST | Ahora | Llamada | Mensaje de antes |
|---|---|---|---|
| 516 | `SIN-SUSTRATO (T-201)` | setns | setns Invalid FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 517 | `SIN-SUSTRATO (T-201)` | unshare | unshare Invalid Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 549 | `SIN-SUSTRATO (T-195)` | io_pgetevents | io_pgetevents Inverted Bounds EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 564 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Context Allocation (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 565 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Unsupported ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 566 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Invalid Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 567 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Null Pointer EFAULT (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 568 | `SIN-SUSTRATO (T-196)` | fspick | fspick Mount Context Pick (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 569 | `SIN-SUSTRATO (T-196)` | fspick | fspick Non-Existent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 570 | `SIN-SUSTRATO (T-196)` | fspick | fspick Invalid Flags EINVAL (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 571 | `SIN-SUSTRATO (T-196)` | fsopen | fsconfig Context Configuration (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 572 | `SIN-SUSTRATO (T-196)` | fsconfig | fsconfig Invalid Descriptor EBADF (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 573 | `SIN-SUSTRATO (T-196)` | fsopen | fsconfig Invalid Command EINVAL (sys_fsconfig, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 574 | `SIN-SUSTRATO (T-198)` | quotactl | quotactl Root Filesystem Quota (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 575 | `SIN-SUSTRATO (T-198)` | quotactl | quotactl Negative ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 576 | `SIN-SUSTRATO (T-198)` | quotactl | quotactl Null Pointer EFAULT (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 577 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Allocation (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 578 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 579 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 580 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_add_rule Path Rule Addition (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; ant |
| 581 | `SIN-SUSTRATO (T-079)` | landlock_add_rule | landlock_add_rule Invalid FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 582 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_add_rule Invalid Type EINVAL (sys_landlock_add_rule, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; an |
| 583 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_restrict_self Sandbox Enforcement (sys_landlock_restrict_self, sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde |
| 584 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Invalid FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 585 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Strict Mode Probe (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 586 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Invalid Operation EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 587 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Strict Flags EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 588 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Strict Args EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 618 | `SIN-SUSTRATO (T-101)` | shmget | shmget Allocate Segment (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 619 | `SIN-SUSTRATO (T-101)` | shmget | shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 620 | `SIN-SUSTRATO (T-101)` | shmget | shmat Attach Segment (sys_shmat, sys_shmget, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valor |
| 621 | `SIN-SUSTRATO (T-101)` | shmget | shmat Invalid Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 622 | `SIN-SUSTRATO (T-101)` | shmget | shmdt Detach Segment (sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 623 | `SIN-SUSTRATO (T-101)` | shmget | shmdt Unaligned EINVAL (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 624 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_STAT Metadata (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 625 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_RMID Removal (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 626 | `SIN-SUSTRATO (T-101)` | shmget | shmctl Invalid Shmid EINVAL (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 627 | `SIN-SUSTRATO (T-101)` | shmget | semget Allocate Semaphore Set (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 628 | `SIN-SUSTRATO (T-101)` | shmget | semget Negative Count EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 629 | `SIN-SUSTRATO (T-101)` | shmget | semop Atomic Operations (sys_semop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 630 | `SIN-SUSTRATO (T-101)` | shmget | semop Invalid Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 631 | `SIN-SUSTRATO (T-101)` | shmget | semctl SETVAL & GETVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 632 | `SIN-SUSTRATO (T-101)` | shmget | semctl IPC_RMID Destruction (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 633 | `SIN-SUSTRATO (T-101)` | shmget | msgget Allocate Queue (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 634 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Send Message (sys_msgsnd, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 635 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Invalid Msqid EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 636 | `SIN-SUSTRATO (T-101)` | shmget | msgrcv Receive Message (sys_msgrcv, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 637 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_STAT Metadata (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 638 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_RMID Destruction (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 644 | `SIN-SUSTRATO (T-101)` | shmget | SHM Lifecycle Verification (sys_shmget, sys_shmat, sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 645 | `SIN-SUSTRATO (T-101)` | shmget | SEM Mutex State Machine (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 646 | `SIN-SUSTRATO (T-101)` | shmget | MSG FIFO Queue Ordering (sys_msgget, sys_msgsnd, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 648 | `SIN-SUSTRATO (T-101)` | shmget | POSIX IPC Parallel Churn (sys_shmget, sys_semget, sys_msgget, sys_shmctl, sys_semctl, sys_msgctl: IPC System V sin implementar en Portix, er |
| 649 | `SIN-SUSTRATO (T-101)` | shmget | Syscall Boundary Matrix (sys_semop, sys_msgsnd, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 688 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Empty Config (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 689 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Bounds Check (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 690 | `SIN-SUSTRATO (T-199)` | kexec_file_load | kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 691 | `SIN-SUSTRATO (T-199)` | kexec_file_load | kexec_file_load Descriptor Validation (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 709 | `SIN-SUSTRATO (T-202)` | rseq | rseq Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 710 | `SIN-SUSTRATO (T-202)` | rseq | rseq Invalid Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 711 | `SIN-SUSTRATO (T-202)` | rseq | rseq Null Pointer EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 712 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Instance (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 713 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Params (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 714 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup entries=0 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 715 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup entries>4096 EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 716 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Null EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 717 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 718 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 719 | `SIN-SUSTRATO (T-195)` | io_uring_register | io_uring_register Dispatch (sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 720 | `SIN-SUSTRATO (T-195)` | io_uring_register | io_uring_register Bad FD EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 721 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring Close Cleanup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 727 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname NIS Domain (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 728 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname len=0 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 729 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname len>64 EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 730 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Null EFAULT (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 731 | `SIN-SUSTRATO (T-199)` | swapon | swapon Validation (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 732 | `SIN-SUSTRATO (T-199)` | swapon | swapon Null Path EFAULT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 733 | `SIN-SUSTRATO (T-199)` | swapon | swapon Negative Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 734 | `SIN-SUSTRATO (T-199)` | swapoff | swapoff Validation (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 735 | `SIN-SUSTRATO (T-199)` | swapoff | swapoff Null Path EFAULT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 736 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Port Permissions (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 737 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Out-of-Range EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 738 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Invalid Turn_on EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 739 | `SIN-SUSTRATO (T-139)` | iopl | iopl Level Switching (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 740 | `SIN-SUSTRATO (T-139)` | iopl | iopl Level>3 EINVAL (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 741 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 742 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Invalid Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 743 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Close Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 744 | `SIN-SUSTRATO (T-202)` | userfaultfd | io_uring + uffd Coexistence (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 750 | `SIN-SUSTRATO (T-202)` | userfaultfd | Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 779 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_init Instance Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 780 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_init Invalid Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 781 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Directory Access (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 782 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Invalid Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 783 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 784 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Invalid FD EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 785 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 786 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | sys_name_to_handle_at Handle Generation (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) [valores: |
| 787 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | sys_name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 788 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | sys_name_to_handle_at Null EFAULT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 789 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | sys_name_to_handle_at Invalid Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 790 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | sys_open_by_handle_at Handle Open & Read (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 791 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | sys_open_by_handle_at Invalid Bytes EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 792 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | sys_open_by_handle_at Null EFAULT (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 796 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Memory Remapping (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 797 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 798 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 799 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Bounds ENOMEM (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 800 | `SIN-SUSTRATO (T-197)` | fanotify_init | Ultra Comprehensive Invariance (sys_io_uring_setup, sys_userfaultfd, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes |
| 868 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 869 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Buffer (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 870 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 871 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Dirfd (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 872 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 879 | `SIN-SUSTRATO (T-199)` | adjtimex | sys_adjtimex Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 880 | `SIN-SUSTRATO (T-199)` | adjtimex | sys_adjtimex Null EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 881 | `SIN-SUSTRATO (T-199)` | clock_adjtime | sys_clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 882 | `SIN-SUSTRATO (T-199)` | clock_adjtime | sys_clock_adjtime Invalid Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 883 | `SIN-SUSTRATO (T-199)` | clock_adjtime | sys_clock_adjtime Null EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 891 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd Valid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 892 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 893 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd Invalid Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 905 | `SIN-SUSTRATO (T-200)` | perf_event_open | sys_perf_event_open Invalid Flags EINVAL (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 906 | `SIN-SUSTRATO (T-200)` | perf_event_open | sys_perf_event_open Nonexistent ESRCH (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 907 | `SIN-SUSTRATO (T-200)` | perf_event_open | sys_perf_event_open Valid Config (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 908 | `SIN-SUSTRATO (T-200)` | bpf | sys_bpf Invalid Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 909 | `SIN-SUSTRATO (T-200)` | bpf | sys_bpf Undersized Struct EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 910 | `SIN-SUSTRATO (T-200)` | bpf | sys_bpf Null Uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 911 | `SIN-SUSTRATO (T-196)` | mount_setattr | sys_mount_setattr Invalid Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 912 | `SIN-SUSTRATO (T-196)` | mount_setattr | sys_mount_setattr Null Path EFAULT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 913 | `SIN-SUSTRATO (T-196)` | mount_setattr | sys_mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 914 | `SIN-SUSTRATO (T-196)` | mount_setattr | sys_mount_setattr Undersized Usize EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 950 | `SIN-SUSTRATO (T-200)` | perf_event_open | Ultra Comprehensive Invariance (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 966 | `SIN-SUSTRATO (T-202)` | sendmmsg | sys_sendmmsg Invalid Socket EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 967 | `SIN-SUSTRATO (T-202)` | sendmmsg | sys_sendmmsg Invalid Flags EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 968 | `SIN-SUSTRATO (T-202)` | sendmmsg | sys_sendmmsg Zero Vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 978 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Invalid Semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 979 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Zero Nsops EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 980 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Null Sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 981 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Invalid TvNsec EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 982 | `SIN-SUSTRATO (T-199)` | acct | sys_acct Null Pointer Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 983 | `SIN-SUSTRATO (T-199)` | acct | sys_acct Nonexistent ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 984 | `SIN-SUSTRATO (T-199)` | acct | sys_acct Valid File Success (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 991 | `SIN-SUSTRATO (T-199)` | vhangup | sys_vhangup Execution Success (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 992 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 993 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 994 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Valid Query Success (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1000 | `SIN-SUSTRATO (T-199)` | vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes |
| 1050 | `SIN-SUSTRATO (T-199)` | vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes |
| 1100 | `SIN-SUSTRATO (T-200)` | perf_event_open | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito |
| 1104 | `SIN-SUSTRATO (T-101)` | shmget | SysV Shared Memory Lifecycle (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS |
| 1105 | `SIN-SUSTRATO (T-101)` | shmget | SysV Semaphores Operations (sys_semget, sys_semctl, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1106 | `SIN-SUSTRATO (T-101)` | shmget | SysV Message Queue Snd/Rcv (sys_msgget, sys_msgsnd, sys_msgrcv, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS |
| 1111 | `SIN-SUSTRATO (T-202)` | userfaultfd | sys_userfaultfd Creation & Close (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1112 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_init Lifecycle (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1113 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | sys_name_to_handle_at & open_by_handle (sys_name_to_handle_at, sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes f |
| 1114 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Validation (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1117 | `SIN-SUSTRATO (T-202)` | rseq | sys_rseq Length Validation EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1118 | `SIN-SUSTRATO (T-195)` | io_uring_setup | sys_io_uring_setup Ring Init (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1119 | `SIN-SUSTRATO (T-195)` | io_uring_register | sys_io_uring_register EBADF (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1120 | `SIN-SUSTRATO (T-195)` | io_uring_setup | sys_io_uring_enter Submission Accounting (sys_io_uring_enter, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingi |
| 1121 | `SIN-SUSTRATO (T-199)` | swapoff | sys_swapon & swapoff Null EFAULT (sys_swapon, sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1122 | `SIN-SUSTRATO (T-139)` | iopl | sys_ioperm & sys_iopl Safe Stubs (sys_ioperm, sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1123 | `SIN-SUSTRATO (T-199)` | kexec_load | sys_kexec_load Invalid Flags EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1124 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1128 | `SIN-SUSTRATO (T-199)` | clock_adjtime | adjtimex & clock_adjtime Null EFAULT (sys_adjtimex, sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1130 | `SIN-SUSTRATO (T-202)` | futimesat | mknodat & futimesat Bad dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1150 | `SIN-SUSTRATO (T-200)` | perf_event_open | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito |
| 1172 | `SIN-SUSTRATO (T-202)` | sendmmsg | sys_sendmmsg Bad fd EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1173 | `SIN-SUSTRATO (T-202)` | sendmmsg | recvmmsg/sendmmsg Zero vlen EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1177 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Invalid semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1178 | `SIN-SUSTRATO (T-101)` | shmget | sys_semtimedop Null sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1179 | `SIN-SUSTRATO (T-199)` | acct | sys_acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1180 | `SIN-SUSTRATO (T-199)` | acct | sys_acct Nonexistent File ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1186 | `SIN-SUSTRATO (T-199)` | vhangup | sys_vhangup Invocation (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1187 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Invalid Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1188 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Null Pointer EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1200 | `SIN-SUSTRATO (T-199)` | vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1250 | `SIN-SUSTRATO (T-199)` | vhangup | sched_getaffinity, statvfs, socket, pidfd_open y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1300 | `SIN-SUSTRATO (T-199)` | vhangup | socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1350 | `SIN-SUSTRATO (T-199)` | vhangup | socket, prlimit64, getpgrp, getsid y mas (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1423 | `SIN-SUSTRATO (T-168)` | setdomainname | sys_setdomainname Valid (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1424 | `SIN-SUSTRATO (T-168)` | setdomainname | sys_setdomainname Zero Len (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1425 | `SIN-SUSTRATO (T-168)` | setdomainname | sys_setdomainname Over 64 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1447 | `SIN-SUSTRATO (T-199)` | vhangup | sys_vhangup Terminal Hangup (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1448 | `SIN-SUSTRATO (T-202)` | modify_ldt | sys_modify_ldt Bad Func (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1451 | `SIN-SUSTRATO (T-199)` | swapon | sys_swapon Valid Path (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1452 | `SIN-SUSTRATO (T-199)` | swapon | sys_swapon Bad Path ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1453 | `SIN-SUSTRATO (T-199)` | swapon | sys_swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1454 | `SIN-SUSTRATO (T-199)` | swapoff | sys_swapoff Valid Path (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1455 | `SIN-SUSTRATO (T-199)` | swapoff | sys_swapoff Bad Path ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1456 | `SIN-SUSTRATO (T-139)` | ioperm | sys_ioperm Valid Range (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1457 | `SIN-SUSTRATO (T-139)` | ioperm | sys_ioperm Port Bound EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1458 | `SIN-SUSTRATO (T-139)` | ioperm | sys_ioperm TurnOn EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1459 | `SIN-SUSTRATO (T-139)` | iopl | sys_iopl Valid Level (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1460 | `SIN-SUSTRATO (T-139)` | iopl | sys_iopl Bad Level EINVAL (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1461 | `SIN-SUSTRATO (T-202)` | userfaultfd | sys_userfaultfd Creation (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1462 | `SIN-SUSTRATO (T-202)` | userfaultfd | sys_userfaultfd Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1478 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_init Creation (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1479 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_init Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1480 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_mark Valid Mark (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1481 | `SIN-SUSTRATO (T-197)` | fanotify_init | sys_fanotify_mark Mask 0 EINVAL (sys_fanotify_mark, sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1482 | `SIN-SUSTRATO (T-197)` | fanotify_mark | sys_fanotify_mark Bad fd EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1483 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at Valid (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1484 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1485 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1486 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | open_by_handle_at Valid (sys_open_by_handle_at, sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1487 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | open_by_handle_at EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1488 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Aligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1489 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Unaligned (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1490 | `SIN-SUSTRATO (T-202)` | remap_file_pages | sys_remap_file_pages Size 0 (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1500 | `SIN-SUSTRATO (T-202)` | remap_file_pages | swapon, swapoff, ioperm, iopl y mas (sys_swapon, sys_swapoff, sys_ioperm, sys_iopl, sys_userfaultfd, sys_remap_file_pages sin implementar en |
| 1520 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Valid Path (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1521 | `SIN-SUSTRATO (T-202)` | futimesat | sys_futimesat Nonexistent (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1526 | `SIN-SUSTRATO (T-199)` | adjtimex | sys_adjtimex Valid Buffer (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1527 | `SIN-SUSTRATO (T-199)` | adjtimex | sys_adjtimex NULL EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1528 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime REALTIME (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1529 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime Bad Clock (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1534 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd Bad Cmd (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1535 | `SIN-SUSTRATO (T-198)` | quotactl_fd | sys_quotactl_fd Bad fd EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1536 | `SIN-SUSTRATO (T-200)` | perf_event_open | perf_event_open Bad Flags (sys_perf_event_open sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1537 | `SIN-SUSTRATO (T-200)` | bpf | sys_bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1538 | `SIN-SUSTRATO (T-196)` | mount_setattr | mount_setattr Bad Flags (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1550 | `SIN-SUSTRATO (T-199)` | adjtimex | setxattr, getxattr, removexattr, select y mas (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1551 | `SIN-SUSTRATO (T-101)` | shmget | shmget Valid Creation (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1552 | `SIN-SUSTRATO (T-101)` | shmget | shmat Attach Segment (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1553 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_STAT Query (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1554 | `SIN-SUSTRATO (T-101)` | shmget | shmdt Detach Segment (sys_shmctl, sys_shmget, sys_shmdt, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2 |
| 1555 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_RMID Deletion (sys_shmctl, sys_shmdt, sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS des |
| 1556 | `SIN-SUSTRATO (T-101)` | shmget | shmget Zero Size EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1557 | `SIN-SUSTRATO (T-101)` | shmget | shmget Excess Size EINVAL (sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1558 | `SIN-SUSTRATO (T-101)` | shmget | shmget Negative Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1559 | `SIN-SUSTRATO (T-101)` | shmget | shmat Invalid Shmid (sys_shmget, sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1560 | `SIN-SUSTRATO (T-101)` | shmget | shmat Unaligned Addr Error (sys_shmget, sys_shmat, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1561 | `SIN-SUSTRATO (T-101)` | shmget | shmctl Bad Shmid EINVAL (sys_shmat, sys_shmget, sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1562 | `SIN-SUSTRATO (T-101)` | shmget | shmctl Bad Cmd EINVAL (sys_shmctl, sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1563 | `SIN-SUSTRATO (T-101)` | shmget | semget Valid Creation (sys_shmctl, sys_shmget, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1564 | `SIN-SUSTRATO (T-101)` | shmget | semctl SEM_SETVAL (sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1565 | `SIN-SUSTRATO (T-101)` | shmget | semctl SEM_GETVAL (sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1566 | `SIN-SUSTRATO (T-101)` | shmget | semop Atomic Increment (sys_semctl, sys_semget, sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1567 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop Valid Exec (sys_semget, sys_semop, sys_semctl, sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS d |
| 1568 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop Bad Nsec EINVAL (sys_semtimedop, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1569 | `SIN-SUSTRATO (T-101)` | shmget | semctl IPC_RMID Deletion (sys_semtimedop, sys_semget, sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2 |
| 1570 | `SIN-SUSTRATO (T-101)` | shmget | semget Excess Nsems EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1571 | `SIN-SUSTRATO (T-101)` | shmget | semctl Bad Semnum EINVAL (sys_semctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1572 | `SIN-SUSTRATO (T-101)` | shmget | msgget Valid Creation (sys_semget, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1573 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Transmit Message (sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1574 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_STAT Query (sys_msgsnd, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1575 | `SIN-SUSTRATO (T-101)` | shmget | msgrcv Receive Payload (sys_msgctl, sys_msgget, sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1576 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_RMID Deletion (sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1577 | `SIN-SUSTRATO (T-101)` | shmget | msgget Negative Key EINVAL (sys_msgctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1578 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Bad Msqid EINVAL (sys_msgctl, sys_msgget, sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 1579 | `SIN-SUSTRATO (T-101)` | shmget | msgrcv Empty EAGAIN (sys_msgsnd, sys_msgrcv, sys_msgget, sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde  |
| 1598 | `SIN-SUSTRATO (T-202)` | sendmmsg | sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1600 | `SIN-SUSTRATO (T-101)` | shmget | shmget, shmat, shmdt, shmctl y mas (sys_shmget, sys_shmat, sys_shmdt, sys_shmctl, sys_semget, sys_semctl: IPC System V sin implementar en Po |
| 1601 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Valid Setup (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1602 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Submission (sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1603 | `SIN-SUSTRATO (T-195)` | io_uring_register | io_uring_register Config (sys_io_uring_enter, sys_io_uring_setup, sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; ante |
| 1604 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Zero Entries EINVAL (sys_io_uring_register, sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia e |
| 1605 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Bad FD EBADF (sys_io_uring_register, sys_io_uring_setup, sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; a |
| 1606 | `SIN-SUSTRATO (T-195)` | io_uring_register | io_uring_register Bad Opcode EINVAL (sys_io_uring_setup, sys_io_uring_enter, sys_io_uring_register sin implementar en Portix, -ENOSYS desde  |
| 1607 | `SIN-SUSTRATO (T-202)` | rseq | rseq Valid Registration (sys_io_uring_register, sys_io_uring_setup, sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia ex |
| 1608 | `SIN-SUSTRATO (T-202)` | rseq | rseq Bad Length EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1631 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1632 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1633 | `SIN-SUSTRATO (T-199)` | kexec_file_load | kexec_file_load Bad FD EBADF (sys_kexec_load, sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1638 | `SIN-SUSTRATO (T-199)` | acct | acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1639 | `SIN-SUSTRATO (T-199)` | acct | acct Nonexistent Path ENOENT (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1644 | `SIN-SUSTRATO (T-199)` | vhangup | vhangup Invocation (sys_syslog, sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1645 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Read Action (sys_syslog, sys_vhangup, sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1646 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Bad Func EINVAL (sys_vhangup, sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1650 | `SIN-SUSTRATO (T-199)` | vhangup | io_uring_setup, io_uring_enter, pkey_alloc, mmap y mas (sys_io_uring_setup, sys_io_uring_enter, sys_rseq, sys_vhangup sin implementar en Por |
| 1751 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Valid Config (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1752 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1753 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Excess Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1756 | `SIN-SUSTRATO (T-199)` | swapon | swapon Nonexistent ENOENT (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1757 | `SIN-SUSTRATO (T-199)` | swapon | swapon Neg Flags EINVAL (sys_swapon sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1758 | `SIN-SUSTRATO (T-199)` | swapoff | swapoff Nonexistent ENOENT (sys_swapoff sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1759 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Valid Port Range (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1760 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Excess Port EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1761 | `SIN-SUSTRATO (T-139)` | ioperm | ioperm Bad Turn_On EINVAL (sys_ioperm sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1762 | `SIN-SUSTRATO (T-139)` | iopl | iopl Level 0 (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1763 | `SIN-SUSTRATO (T-139)` | iopl | iopl Level 3 (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1764 | `SIN-SUSTRATO (T-139)` | iopl | iopl Neg Level EINVAL (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1765 | `SIN-SUSTRATO (T-139)` | iopl | iopl Excess Level EINVAL (sys_iopl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1766 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Valid Alloc (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1767 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Bad Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1768 | `SIN-SUSTRATO (T-202)` | userfaultfd | close userfaultfd Cleanup (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1785 | `SIN-SUSTRATO (T-202)` | futimesat | futimesat Existing File (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1786 | `SIN-SUSTRATO (T-202)` | futimesat | futimesat Nonexistent ENOENT (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1787 | `SIN-SUSTRATO (T-202)` | futimesat | futimesat Bad DFD EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1788 | `SIN-SUSTRATO (T-198)` | quotactl | quotactl Neg ID EINVAL (sys_quotactl sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1789 | `SIN-SUSTRATO (T-198)` | quotactl_fd | quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1790 | `SIN-SUSTRATO (T-198)` | quotactl_fd | quotactl_fd Zero Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1791 | `SIN-SUSTRATO (T-198)` | quotactl_fd | quotactl_fd Excess Cmd EINVAL (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1792 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Strict Mode (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1793 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Action Avail (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1794 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1800 | `SIN-SUSTRATO (T-079)` | seccomp | socket, setdomainname, seccomp, capget (sys_setdomainname, sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1801 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Valid Fat32 (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1802 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Valid RamFS (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1803 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Bad Name ENODEV (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1804 | `SIN-SUSTRATO (T-196)` | fsopen | fsopen Bad Flags EINVAL (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1805 | `SIN-SUSTRATO (T-196)` | fsopen | fsmount Unconfigured EINVAL (sys_fsmount, sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1806 | `SIN-SUSTRATO (T-196)` | fsmount | fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1807 | `SIN-SUSTRATO (T-196)` | fsopen | close fsopen Cleanup (sys_fsopen sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1808 | `SIN-SUSTRATO (T-200)` | bpf | bpf Short Size EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1809 | `SIN-SUSTRATO (T-200)` | bpf | bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1818 | `SIN-SUSTRATO (T-196)` | mount_setattr | mount_setattr Bad Flags EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1819 | `SIN-SUSTRATO (T-196)` | mount_setattr | mount_setattr Short Size EINVAL (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1820 | `SIN-SUSTRATO (T-196)` | mount_setattr | mount_setattr Nonexistent ENOENT (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1821 | `SIN-SUSTRATO (T-196)` | mount_setattr | mount_setattr Bad DFD EBADF (sys_mount_setattr sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1822 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1823 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Short Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1824 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1825 | `SIN-SUSTRATO (T-079)` | landlock_add_rule | landlock_add_rule Bad Rule_Type EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1826 | `SIN-SUSTRATO (T-079)` | landlock_add_rule | landlock_add_rule Bad Flags EINVAL (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1827 | `SIN-SUSTRATO (T-079)` | landlock_add_rule | landlock_add_rule Bad Ruleset_FD EBADF (sys_landlock_add_rule sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1828 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Valid (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1829 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1830 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | close landlock Cleanup (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1831 | `SIN-SUSTRATO (T-197)` | fanotify_init | fanotify_init Valid Alloc (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1832 | `SIN-SUSTRATO (T-197)` | fanotify_init | fanotify_init Bad Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1833 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Zero Mask EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1834 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Bad Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1835 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Nonexistent ENOENT (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1836 | `SIN-SUSTRATO (T-197)` | fanotify_init | close fanotify Cleanup (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1837 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at Existing File (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1838 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at Bad Flags EINVAL (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1839 | `SIN-SUSTRATO (T-197)` | name_to_handle_at | name_to_handle_at Nonexistent ENOENT (sys_name_to_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1840 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | open_by_handle_at Short Handle EINVAL (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1841 | `SIN-SUSTRATO (T-197)` | open_by_handle_at | open_by_handle_at Bad DFD EBADF (sys_open_by_handle_at sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1844 | `SIN-SUSTRATO (T-202)` | remap_file_pages | remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1845 | `SIN-SUSTRATO (T-202)` | remap_file_pages | remap_file_pages Zero Size EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1846 | `SIN-SUSTRATO (T-202)` | remap_file_pages | remap_file_pages Bad Flags EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1847 | `SIN-SUSTRATO (T-202)` | remap_file_pages | remap_file_pages Valid 4KB (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1850 | `SIN-SUSTRATO (T-202)` | remap_file_pages | fsopen, landlock_create_ruleset, fanotify_init, remap_file_pages (sys_fsopen, sys_landlock_create_ruleset, sys_fanotify_init, sys_remap_file |
| 1889 | `SIN-SUSTRATO (T-201)` | setns | setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1890 | `SIN-SUSTRATO (T-201)` | unshare | unshare Valid 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1891 | `SIN-SUSTRATO (T-201)` | unshare | unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1900 | `SIN-SUSTRATO (T-201)` | unshare | openat2, sched_setattr, personality, unshare y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1913 | `SIN-SUSTRATO (T-195)` | io_pgetevents | io_pgetevents Min_Nr > Nr EINVAL (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1914 | `SIN-SUSTRATO (T-195)` | io_pgetevents | io_pgetevents Zero Query (sys_io_pgetevents sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1950 | `SIN-SUSTRATO (T-201)` | unshare | kcmp, unshare, personality, getrandom y mas (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1958 | `SIN-SUSTRATO (T-202)` | rseq | sys_rseq Valid Registration (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1959 | `SIN-SUSTRATO (T-202)` | rseq | sys_rseq Bad Len EINVAL (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1960 | `SIN-SUSTRATO (T-202)` | rseq | sys_rseq Null Ptr EFAULT (sys_rseq sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1961 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Valid Entries (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1962 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1963 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1964 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Submit (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1965 | `SIN-SUSTRATO (T-195)` | io_uring_register | io_uring_register Opcode 0 (sys_io_uring_register sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1966 | `SIN-SUSTRATO (T-195)` | io_uring_setup | close io_uring Cleanup (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 1970 | `SIN-SUSTRATO (T-196)` | fspick | fspick Valid Existing Dir (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1971 | `SIN-SUSTRATO (T-196)` | fspick | fspick Nonexistent ENOENT (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1972 | `SIN-SUSTRATO (T-196)` | fsconfig | fsconfig Valid Cmd (sys_fsconfig sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1973 | `SIN-SUSTRATO (T-196)` | fspick | close fs_fd Cleanup (usa el descriptor de sys_fspick, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 1987 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Zero Segments (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1988 | `SIN-SUSTRATO (T-199)` | kexec_load | kexec_load Excess Segments EINVAL (sys_kexec_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1997 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Read Func 0 (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1998 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 1999 | `SIN-SUSTRATO (T-199)` | vhangup | vhangup No-Op (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2022 | `SIN-SUSTRATO (T-202)` | sendmmsg | sendmmsg Bad FD EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2027 | `SIN-SUSTRATO (T-199)` | acct | acct Disable Accounting (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2030 | `PENDIENTE` | syslog | syslog Action 0 (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2031 | `PENDIENTE` | syslog | syslog Bad Action EINVAL (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2032 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime Clock 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2033 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2034 | `SIN-SUSTRATO (T-199)` | adjtimex | adjtimex Query (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2049 | `SIN-SUSTRATO (T-199)` | kexec_file_load | kexec_file_load Bad FD EBADF (sys_kexec_file_load sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2351 | `SIN-SUSTRATO (T-101)` | shmget | shmget IPC_PRIVATE Alloc (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2352 | `SIN-SUSTRATO (T-101)` | shmget | shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2353 | `SIN-SUSTRATO (T-101)` | shmget | shmget Excess Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2354 | `SIN-SUSTRATO (T-101)` | shmget | shmget Neg Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2355 | `SIN-SUSTRATO (T-101)` | shmget | shmat Attach Segment (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0; antes devolvia una direccion  |
| 2356 | `SIN-SUSTRATO (T-101)` | shmget | shmat Bad Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2357 | `SIN-SUSTRATO (T-101)` | shmget | shmat Unaligned EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2358 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_STAT Query (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2359 | `SIN-SUSTRATO (T-101)` | shmget | shmdt Detach Segment (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2360 | `SIN-SUSTRATO (T-101)` | shmget | shmctl IPC_RMID Cleanup (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2361 | `SIN-SUSTRATO (T-101)` | shmget | semget IPC_PRIVATE Alloc (sys_shmdt, sys_shmctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2362 | `SIN-SUSTRATO (T-101)` | shmget | semget Neg Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2363 | `SIN-SUSTRATO (T-101)` | shmget | semget Excess Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2364 | `SIN-SUSTRATO (T-101)` | shmget | semctl SEM_SETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2365 | `SIN-SUSTRATO (T-101)` | shmget | semctl SEM_GETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2366 | `SIN-SUSTRATO (T-101)` | shmget | semop Increment +3 (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2367 | `SIN-SUSTRATO (T-101)` | shmget | semctl SEM_GETVAL 8 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2368 | `SIN-SUSTRATO (T-101)` | shmget | semctl Out-of-Bounds EINVAL (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2369 | `SIN-SUSTRATO (T-101)` | shmget | semop Bad Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2370 | `SIN-SUSTRATO (T-101)` | shmget | semctl IPC_RMID Cleanup (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2371 | `SIN-SUSTRATO (T-101)` | shmget | msgget IPC_PRIVATE Alloc (sys_semop, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2372 | `SIN-SUSTRATO (T-101)` | shmget | msgget Neg Key EINVAL (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2373 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Enqueue Message (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2374 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_STAT Qnum 1 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2375 | `SIN-SUSTRATO (T-101)` | shmget | msgrcv Dequeue Content (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2376 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_STAT Qnum 0 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2377 | `SIN-SUSTRATO (T-101)` | shmget | msgrcv Empty EAGAIN (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2378 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Excess Size EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2379 | `SIN-SUSTRATO (T-101)` | shmget | msgsnd Null Ptr EFAULT (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2380 | `SIN-SUSTRATO (T-101)` | shmget | msgctl IPC_RMID Cleanup (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2443 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Valid 0 (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2444 | `SIN-SUSTRATO (T-168)` | setdomainname | setdomainname Zero Len EINVAL (sys_setdomainname sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2445 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Action ALLOW 0 (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2446 | `SIN-SUSTRATO (T-079)` | seccomp | seccomp Bad Op EINVAL (sys_seccomp sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2454 | `SIN-SUSTRATO (T-201)` | unshare | unshare 0 Returns 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2455 | `SIN-SUSTRATO (T-201)` | unshare | unshare CLONE_FS 0 (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2456 | `SIN-SUSTRATO (T-201)` | unshare | unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2457 | `SIN-SUSTRATO (T-201)` | setns | setns Bad FD EBADF (sys_setns sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2460 | `SIN-SUSTRATO (T-199)` | vhangup | vhangup Returns 0 (sys_vhangup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2499 | `SIN-SUSTRATO (T-202)` | remap_file_pages | remap_file_pages Unaligned EINVAL (sys_remap_file_pages sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2511 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Valid Alloc (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2512 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Zero Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2513 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Excess Entries EINVAL (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2514 | `SIN-SUSTRATO (T-195)` | io_uring_setup | io_uring_setup Null Params EFAULT (sys_io_uring_setup sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2515 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Ring FD 0 (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2516 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Bad FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2517 | `SIN-SUSTRATO (T-195)` | io_uring_setup | close io_uring FD 0 (usa el descriptor de sys_io_uring_setup, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 2518 | `SIN-SUSTRATO (T-195)` | io_uring_enter | io_uring_enter Closed FD EBADF (sys_io_uring_enter sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2521 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Valid Alloc (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2522 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Bad Flags EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2523 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Small Size EINVAL (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2524 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | landlock_create_ruleset Null Ptr EFAULT (sys_landlock_create_ruleset sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2525 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Ruleset 0 (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2526 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Bad Flags EINVAL (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2527 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Bad FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2528 | `SIN-SUSTRATO (T-079)` | landlock_create_ruleset | close Landlock FD 0 (usa el descriptor de sys_landlock_create_ruleset, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 2529 | `SIN-SUSTRATO (T-079)` | landlock_restrict_self | landlock_restrict_self Closed FD EBADF (sys_landlock_restrict_self sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2530 | `SIN-SUSTRATO (T-196)` | fspick | fspick Bad Dfd EBADF (sys_fspick sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2531 | `SIN-SUSTRATO (T-199)` | adjtimex | adjtimex Valid Buffer 0 (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2532 | `SIN-SUSTRATO (T-199)` | adjtimex | adjtimex Null Ptr EFAULT (sys_adjtimex sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2533 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime REALTIME 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2534 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime MONOTONIC 0 (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2535 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime Bad Clock EINVAL (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2536 | `SIN-SUSTRATO (T-199)` | clock_adjtime | clock_adjtime Null Ptr EFAULT (sys_clock_adjtime sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2539 | `SIN-SUSTRATO (T-202)` | futimesat | futimesat Bad Dirfd EBADF (sys_futimesat sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2540 | `SIN-SUSTRATO (T-199)` | acct | acct Disable Accounting 0 (sys_acct sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2541 | `SIN-SUSTRATO (T-196)` | fsmount | fsmount Bad FD EBADF (sys_fsmount sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2549 | `SIN-SUSTRATO (T-201)` | unshare | unshare Bad Flags EINVAL (sys_unshare sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2592 | `SIN-SUSTRATO (T-197)` | fanotify_init | fanotify_init Valid FD (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2593 | `SIN-SUSTRATO (T-197)` | fanotify_init | fanotify_init Bad Flags EINVAL (sys_fanotify_init sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2594 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Bad Flags EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2595 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Mask 0 EINVAL (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2596 | `SIN-SUSTRATO (T-197)` | fanotify_mark | fanotify_mark Bad FD EBADF (sys_fanotify_mark sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2597 | `SIN-SUSTRATO (T-197)` | fanotify_init | close fanotify fd 0 (usa el descriptor de sys_fanotify_init, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 2598 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Valid FD (sys_fanotify_mark, sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2599 | `SIN-SUSTRATO (T-202)` | userfaultfd | userfaultfd Bad Flags EINVAL (sys_userfaultfd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2613 | `SIN-SUSTRATO (T-202)` | sendmmsg | sendmmsg Bad sockfd EBADF (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2614 | `SIN-SUSTRATO (T-202)` | sendmmsg | sendmmsg Bad Flags EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2615 | `SIN-SUSTRATO (T-202)` | sendmmsg | sendmmsg vlen 0 EINVAL (sys_sendmmsg sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2625 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop Neg semid EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2626 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop nsops 0 EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2627 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop Null sops EFAULT (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2628 | `SIN-SUSTRATO (T-101)` | shmget | semtimedop Invalid nsec EINVAL (sys_semtimedop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) |
| 2634 | `PENDIENTE` | syslog | syslog Bad Action EINVAL (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2635 | `PENDIENTE` | syslog | syslog Action 2 Neg Len EINVAL (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2636 | `PENDIENTE` | syslog | syslog Action 2 Null EFAULT (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2637 | `PENDIENTE` | syslog | syslog Action 0 Valid 0 (sys_syslog sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2638 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Bad Func EINVAL (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2639 | `SIN-SUSTRATO (T-202)` | modify_ldt | modify_ldt Null Ptr EFAULT (sys_modify_ldt sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2643 | `SIN-SUSTRATO (T-200)` | bpf | bpf Size < 8 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2644 | `SIN-SUSTRATO (T-200)` | bpf | bpf Size > 4096 EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2645 | `SIN-SUSTRATO (T-200)` | bpf | bpf Null uattr EFAULT (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2646 | `SIN-SUSTRATO (T-200)` | bpf | bpf Bad Cmd EINVAL (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2647 | `SIN-SUSTRATO (T-200)` | bpf | bpf Valid Cmd Alloc FD (sys_bpf sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2648 | `SIN-SUSTRATO (T-200)` | bpf | close bpf fd 0 (usa el descriptor de sys_bpf, que ya no se crea: sin implementar en Portix, -ENOSYS desde 2.2.0) |
| 2649 | `SIN-SUSTRATO (T-198)` | quotactl_fd | quotactl_fd Bad FD EBADF (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2650 | `SIN-SUSTRATO (T-198)` | quotactl_fd | quotactl_fd, getuid, getgid (sys_quotactl_fd sin implementar en Portix, -ENOSYS desde 2.2.0; antes fingia exito) |
| 2690 | retirada | — | /lib/libc.so, /lib/libm.so y /lib/ld-portix.so eran stubs de 512 B (retirados); no hay bibliotecas compartidas propias de Portix que verific |
| 2694 | retirada | — | Ext4 Filesystem: Superblock Magic 0xEF53 & Extent Tree Header 0xF30A |
| 2721 | retirada | — | libstdc++.so.6 real pendiente (stub de 512 B retirado; llega con pkg add de la distro) |
| 2722 | retirada | — | libjvm.so real pendiente (stub de 512 B retirado; no hay JVM en Portix) |
| 2724 | retirada | — | Ext4 Filesystem Extent Tree Data Structures (Ext4ExtentHeader) |
| 2725 | retirada | — | Epoch LVIII Grand Master Conformance (stubs libjvm.so/libstdc++.so.6 retirados; no existe prueba real de Java/Python/C++) |
| 2733 | retirada | — | Ext4 JBD2 Journaling Block Device Transactional Header Validation |
| 2734 | retirada | — | Ext4 JBD2 Atomic Transaction Commit & Descriptor Block Layout |
| 3081 | retirada | — | PDP Surface Commit & Frame Synchronization |
| 3083 | retirada | — | PDP Subsurface & Overlay Hierarchy |
| 3087 | retirada | — | Strict Horizontal Text Clipping in Window Canvas |
| 3107 | retirada | — | Vertical Separation between History and Input Prompt |
| 3109 | retirada | — | Elimination of Destructive Solid Box Blink |
| 3112 | `PENDIENTE` | — | Input Buffer Line Editing & Backspace Handling |
| 3118 | retirada | — | DDA Raycasting Angle & Camera Plane Geometry |
| 3159 | `SIN-SUSTRATO (T-184)` | — | Circular DMA Buffer for Glitch-Free Playback |
| 3216 | retirada | — | text overflow clipping and boundary guarding in terminal windows verified |
| 3232 | `PENDIENTE` | — | linear framebuffer detection via gop and vbe interfaces verified |
| 3244 | retirada | — | containerized and hypervisor guest boundary verification verified |
| 3251 | retirada | — | cpu thermal zone temperature query and throttling thresholds verified |
| 3252 | retirada | — | ac adapter and battery power status reporting in /sys/power verified |
| 3270 | `SIN-SUSTRATO (T-079)` | — | seccomp-style syscall filtering table and bpf filter validation verified |
| 3304 | `PENDIENTE` | — | nvme namespace (nsid 1) lba formatting (512b / 4096b block size) verified |
| 3317 | retirada | — | custom ip packet emission with header injection (ip_hdrincl) verified |
| 3319 | retirada | — | pure rust packet filter engine with input, output, forward chains verified |
| 3321 | retirada | — | firewall filter actions: silent drop and active icmp reject verified |
| 3324 | retirada | — | network packet checksum verification at ingress filter stage verified |
| 3330 | retirada | — | simd-vectorized 128-bit block alpha blending for translucent window surfaces verified |
| 3339 | retirada | — | 10,000-line circular scrollback buffer in userspace terminal ram verified |
| 3343 | retirada | — | configurable cursor styling: block, vertical bar, underline, blinking/solid verified |
| 3346 | retirada | — | ext4 extent tree root header parsing (ext4_extent_header, eh_magic = 0xf30a) verified |
| 3350 | retirada | — | ext4 superblock feature flags: incompat_extents & 256-byte inode structures verified |
| 3354 | retirada | — | ext4 crc32c checksum validation across metadata blocks and superblocks verified |
| 3363 | retirada | — | seamless optical media mounting into vfs namespace under /mnt/cdrom verified |
| 3378 | `SIN-SUSTRATO (T-184)` | — | hda response input ring buffer (rirb) dma buffer setup and interrupt pacing verified |
| 3384 | retirada | — | xhci root hub port speed negotiation (superspeed 5gbps / highspeed 480mbps) verified |
| 3406 | retirada | — | cross-platform hardware abstraction layer (hal) interface verified |
| 3411 | retirada | — | generic interrupt controller (gicv2/gicv3) distributor (gicd) & cpu interface (gicc) verified |
| 3444 | retirada | — | overflow detection and clipping rectangular boundaries enforcement verified |
| 3449 | retirada | — | browser navigation chrome (url input bar, back, forward, reload buttons) verified |
| 3480 | retirada | — | vfs multi-filesystem coexistence (cow, fat32, ext2, ext4, iso9660) verified |
| 3483 | retirada | — | dual-stack ipv4/ipv6 packet pipeline distributed across smp queues |
| 3486 | `SIN-SUSTRATO (T-125)` | — | virtio-gpu pci device probe (vendor 0x1af4, device 0x1050) verified |
| 3489 | retirada | — | virtio feature negotiation (virtio_gpu_f_virgl 3d & edid features) verified |
| 3491 | `SIN-SUSTRATO (T-125)` | — | virtio-gpu control queue and cursor queue initialization verified |
| 3492 | `SIN-SUSTRATO (T-125)` | — | virtio-gpu display information query (virtio_gpu_cmd_get_display_info) verified |
| 3493 | `SIN-SUSTRATO (T-125)` | — | virtio-gpu scanout surface resolution setup (1024x768x32 bpp) verified |
| 3496 | `SIN-SUSTRATO (T-125)` | — | virtio_gpu_cmd_resource_create_2d header format (b8g8r8a8_unorm) verified |
| 3497 | `SIN-SUSTRATO (T-125)` | — | memory backing allocation (virtio_gpu_cmd_resource_attach_backing) verified |
| 3498 | `SIN-SUSTRATO (T-125)` | — | pixel transfer to host (virtio_gpu_cmd_transfer_to_host_2d) bounding box verified |
| 3499 | `SIN-SUSTRATO (T-125)` | — | resource binding to display scanout (virtio_gpu_cmd_set_scanout) verified |
| 3500 | `SIN-SUSTRATO (T-125)` | — | hardware display refresh and flush (virtio_gpu_cmd_resource_flush) verified |
| 3501 | `SIN-SUSTRATO (T-125)` | — | hardware cursor update and positioning (virtio_gpu_cmd_update_cursor) verified |
| 3503 | `SIN-SUSTRATO (T-125)` | — | window compositor acceleration backend switch to virtio-gpu verified |
| 3504 | `SIN-SUSTRATO (T-125)` | — | transparent fallback from vbe linear fb to virtio-gpu hardware acceleration verified |
| 3510 | `SIN-SUSTRATO (T-184)` | — | circular mix buffer with double dma buffering preventing underrun verified |
| 3511 | retirada | — | soft-clipping peak limiter algorithm preventing digital harmonic distortion verified |
| 3512 | retirada | — | real-time biquad iir low-pass filter effect insertion verified |
| 3514 | retirada | — | unified audio mixing device /dev/audio_mix exposed in vfs namespace verified |
| 3519 | retirada | — | 16-voice polyphonic allocation with oldest-voice stealing algorithm verified |
| 3526 | `SIN-SUSTRATO (T-130)` | — | hardware virtualization cpu extensions probe (cpuid.1:ecx.vmx[bit 5]) verified |
| 3527 | `SIN-SUSTRATO (T-130)` | — | msr ia32_vmx_basic read (vmcs revision id, size and 32/64-bit addressing) verified |
| 3528 | `SIN-SUSTRATO (T-130)` | — | msr ia32_feature_control audit (lock bit 0, vmxon outside smx bit 2) verified |
| 3529 | `SIN-SUSTRATO (T-130)` | — | virtualization enable in control register cr4.vmxe[bit 13] verified |
| 3530 | `SIN-SUSTRATO (T-130)` | — | 4kb-aligned vmxon memory region allocation with revision id initialization verified |
| 3531 | `SIN-SUSTRATO (T-130)` | — | vmx root operation entry instruction (vmxon) verified |
| 3532 | `SIN-SUSTRATO (T-130)` | — | amd secure virtual machine (svm) alternative extensions probe verified |
| 3533 | `SIN-SUSTRATO (T-130)` | — | vmcs execution controls capabilities (pin-based, primary/secondary proc) verified |
| 3534 | `SIN-SUSTRATO (T-130)` | — | vmcs vm-exit controls and vm-entry controls capabilities reading verified |
| 3536 | `SIN-SUSTRATO (T-130)` | — | 4kb-aligned virtual machine control structure (vmcs) memory allocation verified |
| 3537 | `SIN-SUSTRATO (T-130)` | — | vmclear instruction execution to initialize inactive vmcs state verified |
| 3538 | `SIN-SUSTRATO (T-130)` | — | vmptrld instruction execution to set active working vmcs pointer verified |
| 3576 | retirada | — | simultaneous virtio-gpu rendering while midi synth streams multichannel pcm verified |
| 3577 | `SIN-SUSTRATO (T-130)` | — | secure hardware virtualization isolation between vmx guest and host kernel verified |
| 3587 | `PENDIENTE` | — | wayland binary wire protocol message header format (32-bit object id, 16-bit opcode, 16-bit size) verified |
| 3589 | `PENDIENTE` | — | binding of wl_compositor interface and dynamic allocation of wl_surface objects verified |
| 3593 | `PENDIENTE` | — | atomic binding of buffers to surfaces via wl_surface::attach and commit synchronization verified |
| 3594 | `PENDIENTE` | — | damaged region notification via wl_surface::damage for differential screen blitting verified |
| 3596 | retirada | — | initialization of virgl 3d command channel over kernel virtio-gpu device (VIRTIO_GPU_F_VIRGL) verified |
| 3597 | retirada | — | virgl 3d command stream encoding (VIRGL_CCMD_CREATE_RESOURCE, RESOURCE_INLINE_WRITE) verified |
| 3598 | retirada | — | vertex and fragment shader compilation and binding pipeline for hardware-accelerated 3d rendering |
| 3601 | retirada | — | real-time gpu-accelerated gaussian blur shader filter for translucent window acrylic effects verified |
| 3603 | retirada | — | atomic swap chain buffer flips on virtio-gpu backend eliminating all visual tearing and artifacts verified |
| 3604 | retirada | — | direct mapping of wayland client surfaces into hardware gpu textures for zero-copy composition verified |
| 3650 | `SIN-SUSTRATO (T-202)` | — | sys_getcpu syscall (#309) reporting active cpu identifier and numa node verified |
| 3667 | retirada | — | streaming of wayland surface display buffers over secure encrypted ssh tunnels verified |
| 3671 | retirada | — | total memory isolation between wayland client buffers, ssh descriptors and tls 1.3 key material verified |
| 3672 | retirada | — | sustained 60 fps wayland compositor rendering under heavy multi-core secondary cpu workloads verified |
| 3680 | retirada | — | harmonious coexistence of cow b-tree, fat32 and vfs with wayland 3d and ssh subsystems verified |
| 3693 | retirada | — | default control pipe (endpoint 0) packet transfer with setup, data and status stages |
| 3696 | retirada | — | usb human interface device (hid) descriptor parsing for keyboards, mice and gamepads verified |
| 3728 | retirada | — | ticcmd_t player input packet packing and transmission across local network verified |
| 3737 | retirada | — | bluetooth host controller interface (hci) transport over usb bulk endpoints verified |
| 3739 | retirada | — | logical link control and adaptation protocol (l2cap) channel multiplexing verified |
| 3741 | retirada | — | bluetooth secure simple pairing (ssp) with numeric comparison and elliptic curve key exchange verified |
| 3744 | retirada | — | virtual bluetooth audio sink device exposed in /dev/bluetooth_audio verified |
| 3747 | retirada | — | ieee 802.11 mac frame header formatting and radiotap header parsing verified |
| 3748 | retirada | — | passive beacon scanning and ssid discovery with rssi signal strength calculation verified |
| 3749 | retirada | — | 802.11 authentication and association state machine transition verified |
| 3753 | retirada | — | dhcp lease acquisition over wireless interface wlan0 verified |
| 3757 | `SIN-SUSTRATO (T-200)` | — | kernel ring 0 ebpf register file (r0-r10) and 64-bit instruction interpreter verified |
| 3758 | `SIN-SUSTRATO (T-200)` | — | ebpf instruction set: alu64 operations, jump conditions and atomic memory additions verified |
| 3759 | `SIN-SUSTRATO (T-200)` | — | formal in-kernel bytecode safety verifier: bounded loops, valid memory access and stack depth verified |
| 3760 | `SIN-SUSTRATO (T-200)` | — | ebpf generic maps: bpf_map_type_hash and bpf_map_type_array for lockless userspace telemetry verified |
| 3762 | `SIN-SUSTRATO (T-200)` | — | bpf helper function calls (bpf_ktime_get_ns, bpf_probe_read, bpf_map_update_elem) verified |
| 3764 | `SIN-SUSTRATO (T-200)` | — | zero-overhead unhooking and detachment of ebpf filters on process termination verified |
| 3786 | retirada | — | vkCreateInstance validates VkApplicationInfo with apiVersion = VK_API_VERSION_1_3 |
| 3787 | retirada | — | vkEnumeratePhysicalDevices discovers VirtIO-GPU Venus / Virgl 3D device verified |
| 3788 | retirada | — | vkGetPhysicalDeviceProperties reports deviceType = VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU verified |
| 3789 | retirada | — | vkGetPhysicalDeviceFeatures reports geometry and tessellation shaders supported verified |
| 3803 | retirada | — | vkQueueSubmit dispatches command buffer batch to VirtIO-GPU 3D virtqueue verified |
| 3804 | retirada | — | vkQueueWaitIdle synchronizes GPU completion ensuring frame rendering verified |
| 3808 | retirada | — | reading generator magic identifying Portix Sovereign Shader Compiler 0x00080001 verified |
| 3810 | retirada | — | decoding of OpCapability Shader opcode 17 for graphics shader pipelines |
| 3819 | retirada | — | evaluation of diffuse Phong lighting model Id = max(0, N dot L) verified |
| 3821 | retirada | — | interleaving of OpVariable Input and OpVariable Output in shader registers verified |
| 3822 | retirada | — | dynamic linkage of vertex buffer attributes to vertex shader inputs verified |
| 3823 | retirada | — | clipping of normalized device coordinates NDC to canonical cube bounds [-1, 1]^3 verified |
| 3824 | retirada | — | homogeneous perspective division (x/w, y/w, z/w) for conical camera projection verified |
| 3825 | retirada | — | complete shader pipeline compilation and execution with zero memory panics |
| 3829 | retirada | — | VkPipelineVertexInputStateCreateInfo mapping position and normal attributes verified |
| 3830 | retirada | — | VkPipelineInputAssemblyStateCreateInfo with VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST verified |
| 3831 | retirada | — | VkPipelineRasterizationStateCreateInfo with cullMode BACK and frontFace CCW verified |
| 3836 | retirada | — | emission of VIRTIO_GPU_CMD_CTX_CREATE creating isolated 3D context verified |
| 3837 | retirada | — | association of physical memory resource to 3D context via VIRTIO_GPU_CMD_CTX_ATTACH_RESOURCE verified |
| 3838 | retirada | — | host capability query via VIRTIO_GPU_CMD_GET_CAPSET for VIRGL_RENDERER_CAPSET_VENUS (4) verified |
| 3839 | retirada | — | allocation of contiguous blob resource via VIRTIO_GPU_CMD_RESOURCE_CREATE_BLOB verified |
| 3840 | retirada | — | blob memory mapping to kernel physical address space via VIRTIO_GPU_CMD_RESOURCE_MAP_BLOB verified |
| 3841 | retirada | — | packaging and submission of Vulkan 3D command stream via VIRTIO_GPU_CMD_SUBMIT_3D verified |
| 3842 | retirada | — | synchronization via virtqueue fencing flags = VIRTIO_GPU_FLAG_FENCE verified |
| 3843 | retirada | — | unmapping and release of blob resource via VIRTIO_GPU_CMD_RESOURCE_UNMAP_BLOB verified |
| 3844 | retirada | — | context detachment and destruction via VIRTIO_GPU_CMD_CTX_DESTROY verified |
| 3846 | retirada | — | initialization of VkSurfaceKHR presentation surface bound to VirtIO-GPU scanout verified |
| 3847 | retirada | — | vkGetPhysicalDeviceSurfaceCapabilitiesKHR reports triple buffering minImageCount = 3 verified |
| 3848 | retirada | — | vkGetPhysicalDeviceSurfaceFormatsKHR reports native 32bpp sRGB color format verified |
| 3849 | retirada | — | vkGetPhysicalDeviceSurfacePresentModesKHR confirms VK_PRESENT_MODE_MAILBOX_KHR mode verified |
| 3853 | retirada | — | vkQueuePresentKHR presents completed frame to primary screen scanout verified |
| 3855 | retirada | — | clean destruction of VkSwapchainKHR freeing allocated scanout surfaces verified |
| 3859 | retirada | — | depth interpolation in 16-bit Z-buffer for hidden surface removal verified |
| 3862 | retirada | — | rendering of 3D prism and cube with 12 triangles at stable 60 FPS verified |
| 3864 | retirada | — | automatic clipping and culling of triangles outside viewing frustum verified |
| 3871 | retirada | — | systray status indicators for Wi-Fi, Bluetooth, volume, RAM meter and digital clock verified |
| 3894 | retirada | — | audio mixer sample mixing clipping prevention and saturation protection verified |
| 3907 | retirada | — | package category filtering across system, development, graphics, and games verified |
| 3919 | retirada | — | live kernel REST telemetry endpoint /api/telemetry producing valid JSON output verified |
| 3936 | `PENDIENTE` | — | Wayland protocol wl_display and registry dispatching verified |
| 3939 | retirada | — | decoupled client-side surface rendering without kernel lock contention verified |
| 3943 | `PENDIENTE` | — | Wayland surface commit and damage region redraw clipping verified |
| 3960 | `PENDIENTE` | — | interactive shell stream filter grep pattern matching verified |
| 3961 | `PENDIENTE` | — | interactive shell stream filter wc line, word and byte accounting verified |
| 3962 | `PENDIENTE` | — | stream head and tail truncation filters verified |
| 3966 | retirada | — | Ext4 Superblock & Magic 0xEF53 Invariance Verified |
| 3967 | retirada | — | Ext4 Extent Tree Header & Magic 0xF30A Verified |
| 3968 | retirada | — | Ext4 Leaf Extent Block Address Mapping Verified |
| 3969 | retirada | — | Ext4 Block Group Descriptor Allocation Bitmaps Verified |
| 3974 | retirada | — | Ext4 Transactional Journal Recovery & Checkpoint Verified |
| 3976 | retirada | — | 3D Model Coordinate Space & 8 Unit Vertices Verified |
| 3979 | retirada | — | 3D Dual-Axis Euler Rotation Matrix Transformation Verified |
| 3981 | retirada | — | 2D Screen Space Normal Cross-Product Backface Culling Verified |
| 3982 | retirada | — | Gouraud & Lambertian Directional Surface Lighting Evaluation Verified |
| 3986 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWPID Flag & Virtual PID 1 Namespace Mapping Verified |
| 3987 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWNS Flag & Private Mount VFS Table Isolation Verified |
| 3988 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWNET Flag & Isolated Network Loopback Interface Verified |
| 3989 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWUTS Hostname & Domain Isolation Verified |
| 3990 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWIPC System V & POSIX Message Queue Isolation Verified |
| 3991 | `SIN-SUSTRATO (T-201)` | — | Linux CLONE_NEWUSER UID & GID Mapping Credentials Verified |
| 3992 | `SIN-SUSTRATO (T-201)` | — | Cgroups Memory Controller Hard Limit Allocation Enforcement Verified |
| 3993 | `SIN-SUSTRATO (T-201)` | — | Cgroups CPU Bandwidth Quota & Period Scheduling Throttle Verified |
| 3994 | retirada | — | Container Sandbox Lifecycle (Create, Isolation, Teardown) Verified |
| 4026 | `SIN-SUSTRATO (T-198)` | — | FUSE Kernel Device /dev/fuse Registration |
| 4027 | `SIN-SUSTRATO (T-198)` | — | FUSE Protocol Initialization (FUSE_INIT v7.31) |
| 4028 | `SIN-SUSTRATO (T-198)` | — | FUSE Message Packet Header Structure (In/Out) |
| 4029 | `SIN-SUSTRATO (T-198)` | — | FUSE Lookup & Getattr Request Dispatching |
| 4030 | `SIN-SUSTRATO (T-198)` | — | FUSE Read & Write Buffer Exchange |
| 4031 | `SIN-SUSTRATO (T-198)` | — | FUSE Readdir Directory Listing Stream |
| 4046 | retirada | — | VirtIO-GPU PCI Device Header & 3D Feature Negotiation |
| 4048 | retirada | — | VirtIO-GPU Context Creation (VIRTIO_GPU_CMD_CTX_CREATE) |
| 4049 | retirada | — | VirtIO-GPU 3D Resource Allocation (RESOURCE_CREATE_3D) |
| 4050 | retirada | — | VirglRenderer 3D Command Stream Dispatch (SUBMIT_3D) |
| 4053 | `SIN-SUSTRATO (T-125)` | — | DRM IOCTL Interface & Driver Version Handshake |
| 4054 | `SIN-SUSTRATO (T-125)` | — | KMS Plane & Framebuffer Scanout Format XR24 |
| 4072 | retirada | — | Soft-Clipping Limiter Dynamic Headroom Protection |
| 4076 | retirada | — | LUKS2 Canonical Header Magic & Version 2 |
| 4079 | retirada | — | Sector-by-Sector Transparent Encryption (dm-crypt) |
| 4082 | retirada | — | Btrfs-style B-Tree Subvolume Hierarchy (@rootfs) |
| 4096 | `SIN-SUSTRATO (T-130)` | — | CPUID VMX Extension Detection (CPUID.1:ECX[5]) |
| 4097 | `SIN-SUSTRATO (T-130)` | — | CR4.VMXE Bit Enablement & VMXON 4KB Region |
| 4098 | `SIN-SUSTRATO (T-130)` | — | VMCS Page Allocation & Revision ID Initialization |
| 4099 | `SIN-SUSTRATO (T-130)` | — | VMCS Host-State Fields (HOST_RIP, HOST_RSP, HOST_CR3) |
| 4100 | `SIN-SUSTRATO (T-130)` | — | VMCS Guest-State Fields (GUEST_RIP, GUEST_RSP, GUEST_CR3) |
| 4126 | retirada | — | Unix Domain Socket Wayland Endpoint /run/user/1000/wayland-0 |
| 4127 | `PENDIENTE` | — | Protocol Interface Registry Binding (wl_compositor & wl_shm) |
| 4128 | `PENDIENTE` | — | XDG Shell Surface Lifecycle (xdg_wm_base & xdg_toplevel) |
| 4132 | `SIN-SUSTRATO (T-006)` | — | XWayland X11 Socket Listening /tmp/.X11-unix/X0 (DISPLAY=:0) |
| 4133 | `SIN-SUSTRATO (T-006)` | — | X11 Protocol Request Translation to Wayland Surface |
| 4134 | `SIN-SUSTRATO (T-006)` | — | Multi-Seat Input Event Dispatch (Pointer, Keyboard Focus) |
| 4141 | `SIN-SUSTRATO (T-075)` | — | RCU Read-Side Critical Section Lockless Concurrency |
| 4143 | `SIN-SUSTRATO (T-075)` | — | Synchronous Grace Period Barrier (synchronize_rcu) |
| 4144 | `SIN-SUSTRATO (T-075)` | — | Deferred Memory Reclamation Callbacks (call_rcu) |
| 4150 | retirada | — | WireGuard Tunnel Interface State & MTU 1420 |
| 4153 | `SIN-SUSTRATO (T-200)` | — | eBPF/XDP Hook Registration on Intel e1000 Driver |
| 4154 | `SIN-SUSTRATO (T-200)` | — | eBPF/XDP Actions (XDP_PASS, XDP_DROP, XDP_REDIRECT) |
| 4156 | retirada | — | Vulkan 1.3 Header Version & API Version Conformance (VK_API_VERSION_1_3) |
| 4159 | retirada | — | Vulkan Physical Device Enumeration (VirtIO-GPU Venus & Software Rasterizer) |
| 4160 | retirada | — | Vulkan Graphics Pipeline State Object (PSO) & Z-Buffer |
| 4161 | retirada | — | Separable Gaussian Blur 1D Convolution Filter Kernel |
| 4164 | retirada | — | Wayland Compositor 60 FPS Frame Sync & Damage Tracking |
| 4196 | `PENDIENTE` | — | Wayland wl_seat Multi-Device Protocol & Capabilities Bitmask |
| 4214 | retirada | — | Multi-Socket Packet Demultiplexing and Filter Matching |
| 4222 | retirada | — | Soft-Clipping Limiter for 16-Bit PCM Overflow Prevention |
| 4223 | retirada | — | 3D Spatial Audio Positioning and Distance Attenuation Model |
| 4226 | `SIN-SUSTRATO (T-195)` | — | io_uring Submission & Completion Queue Ring Buffers Memory Mapping |
| 4233 | `SIN-SUSTRATO (T-195)` | — | io_uring Async Epoll Notification Bridge (IORING_OP_POLL_ADD) |
| 4237 | retirada | — | Battery Capacity Percentage Telemetry (_BST / _BIF) |
| 4242 | retirada | — | Real-Time Battery Life Estimation Algorithm (Discharge Rate) |
| 4243 | retirada | — | Thermal Zone Temperature Sensor Query (ACPI _TMP) |
| 4244 | retirada | — | Portix-Bar Live Battery & Power Profile Status Display |
| 4261 | retirada | — | Target RootFS Filesystem Verification (Ext4 / FAT32) |
| 4266 | `SIN-SUSTRATO (T-201)` | — | CLONE_NEWNS Mount Namespace Isolation Bitmask Verification |
| 4267 | `SIN-SUSTRATO (T-201)` | — | CLONE_NEWUTS Hostname and Domainname Separation |
| 4268 | `SIN-SUSTRATO (T-201)` | — | CLONE_NEWPID Process ID Virtualization (Child PID 1) |
| 4270 | `SIN-SUSTRATO (T-201)` | — | sys_unshare Detaching Active Process Calling Namespace |
| 4271 | `SIN-SUSTRATO (T-201)` | — | sys_unshare Invalid Flags Rejection with -EINVAL |
| 4272 | `SIN-SUSTRATO (T-201)` | — | sys_setns Attachment to Open Namespace File Descriptor |
| 4276 | retirada | — | PortixContainer Definition and Initialization Lifecycle |
| 4278 | `SIN-SUSTRATO (T-201)` | — | cgroups v2 cpu.max Quota and Period Enforcement |
| 4279 | `SIN-SUSTRATO (T-201)` | — | cgroups v2 memory.max High Watermark Limit Accounting |
| 4280 | `SIN-SUSTRATO (T-201)` | — | cgroups v2 pids.max Fork Bomb Prevention Guard |
| 4282 | retirada | — | Container State Transitions (Stopped -> Running -> Stopped) |
| 4283 | `SIN-SUSTRATO (T-201)` | — | cgroups v2 Memory Reclamation on Container Teardown |
| 4284 | retirada | — | Zero-Overhead Ephemeral Container Execution Pipeline |
| 4286 | `SIN-SUSTRATO (T-079)` | — | SECCOMP_RET_ALLOW Default Whitelist Passthrough |
| 4287 | `SIN-SUSTRATO (T-079)` | — | SECCOMP_RET_KILL Immediate Malicious Process Termination |
| 4288 | `SIN-SUSTRATO (T-079)` | — | SECCOMP_RET_ERRNO Graceful EPERM Error Simulation |
| 4289 | `SIN-SUSTRATO (T-079)` | — | Seccomp-BPF Instruction Filter Compilation and Matching |
| 4300 | retirada | — | Wayland xdg_toplevel Web Surface Interactive Viewport |
| 4301 | retirada | — | Smooth Vertical Scrolling and Viewport Clipping |
| 4307 | retirada | — | Microphone HDA DMA Input Stream Allocation and Sampling |
| 4310 | retirada | — | Microphone Peak Level Meter Telemetry in Ring-3 |
| 4312 | retirada | — | PCM16 Audio Input Noise Gate and Anti-Pop Filter |
| 4314 | retirada | — | Microphone Mute Toggle and Indicator State Synchronization |
| 4316 | retirada | — | Display Backlight Pulse Width Modulation (PWM) Duty Cycle |
| 4322 | retirada | — | Instant Wake on Input Event and Backlight Restoration |
| 4323 | retirada | — | ACPI Video Extension (_BCM / _BQC) Control Interface |
| 4324 | retirada | — | Backlight Power Off Mode on Zero Brightness |
| 4326 | retirada | — | ACPI S3 Sleep State Transition Handshake |
| 4336 | retirada | — | ACPI S4 Hibernation State Trigger and Synchronization |
| 4339 | retirada | — | SHA-512 Cryptographic Signature Verification of Hibernation Image |
| 4340 | retirada | — | Dedicated Swap Partition Hibernation Header Deployment |
| 4342 | retirada | — | UEFI / BIOS Bootloader Hibernation Image Detection |
| 4346 | retirada | — | Thermal Zone Temperature Sensor Periodic Acquisition (_TMP) |
| 4349 | retirada | — | Critical System Shutdown Thermal Guard (_CRT = 100 Celsius) |
| 4352 | retirada | — | Thermal Hysteresis Deadband to Prevent Rapid Fan Oscillation |
| 4353 | retirada | — | Multi-Zone Thermal Matrix Balancing (CPU vs GPU vs Ambient) |
| 4356 | `SIN-SUSTRATO (T-130)` | — | CPUID Hardware Virtualization Feature Flag Detection (VMX / SVM) |
| 4357 | `SIN-SUSTRATO (T-130)` | — | MSR IA32_FEATURE_CONTROL Lock and VMXON Enablement |
| 4358 | `SIN-SUSTRATO (T-130)` | — | VMXON Region 4KB Page Alignment and Physical Pointer Setup |
| 4359 | `SIN-SUSTRATO (T-130)` | — | VMCS Structure Initialization and Revision ID Matching |
| 4360 | `SIN-SUSTRATO (T-130)` | — | VMCS Guest State Setup (CS, SS, DS, ES, CR0, CR3, CR4, RIP, RSP) |
| 4361 | `SIN-SUSTRATO (T-130)` | — | VMCS Host State Setup (Host Segment Selectors, CR3, RIP, RSP) |
| 4362 | `SIN-SUSTRATO (T-130)` | — | VMPTRLD Pointer Activation and VMCS Cache Loading |
| 4366 | `SIN-SUSTRATO (T-130)` | — | /dev/kvm Character Device Node Registration and Major/Minor |
| 4367 | `SIN-SUSTRATO (T-130)` | — | KVM_GET_API_VERSION Conformance Handshake (Version 12) |
| 4368 | `SIN-SUSTRATO (T-130)` | — | KVM_CREATE_VM Virtual Machine Instance Creation Ioctl |
| 4369 | `SIN-SUSTRATO (T-130)` | — | KVM_SET_USER_MEMORY_REGION Guest Physical Memory Mapping |
| 4371 | `SIN-SUSTRATO (T-130)` | — | KVM_CREATE_VCPU Virtual Core Allocation and ID Binding |
| 4372 | `SIN-SUSTRATO (T-130)` | — | KVM_RUN Execution Loop and VM-Exit Reason Translation |
| 4387 | retirada | — | ML-KEM-768 Public Key Generation and Matrix Multiplication |
| 4388 | retirada | — | ML-KEM-768 Key Encapsulation Mechanism (KEM) Handshake |
| 4389 | retirada | — | ML-KEM-768 Decapsulation and 256-Bit Shared Secret Derivation |
| 4390 | retirada | — | ML-DSA-65 Digital Signature Algorithm Keypair Generation |
| 4391 | retirada | — | ML-DSA-65 Deterministic Message Signing Pipeline |
| 4392 | retirada | — | ML-DSA-65 Signature Verification and Rejection of Forgeries |
| 4393 | retirada | — | Hybrid Post-Quantum TLS 1.3 Key Exchange (X25519 + ML-KEM-768) |
| 4396 | retirada | — | Bluetooth USB / UART Host Controller Interface (HCI) Commands |
| 4398 | retirada | — | Logical Link Control and Adaptation Protocol (L2CAP) Channels |
| 4403 | retirada | — | Bluetooth Low Energy (BLE) Generic Attribute Profile (GATT) |
| 4406 | retirada | — | IEEE 802.11 Beacon Frame Parsing and SSID Extraction |
| 4414 | retirada | — | 802.11ac / 802.11ax High-Throughput Aggregation (A-MPDU) |
| 4419 | `SIN-SUSTRATO (T-200)` | — | eBPF Dynamic Tracepoint Registry and Context Dispatcher |
| 4420 | `SIN-SUSTRATO (T-200)` | — | eBPF BPF_MAP_TYPE_HASH Real-Time Metrics Aggregator |
| 4422 | `SIN-SUSTRATO (T-200)` | — | Syscall Latency Histogram Profiling via eBPF Engine |
| 4426 | retirada | — | Internet Printing Protocol (IPP/2.0) HTTP Request Serialization |
| 4427 | retirada | — | mDNS Multicast DNS Daemon (_ipp._tcp.local) Discovery |
| 4431 | retirada | — | Network Printer Socket Protocol (AppSocket / RAW 9100) |
| 4432 | retirada | — | Printer Consumables Status Query (Ink / Paper Level) |
| 4434 | retirada | — | Local USB Printer Class Descriptor Detection (USB 0x07) |
| 4446 | retirada | — | Vulkan Compute Pipeline Layout and Descriptor Set Binding |
| 4447 | retirada | — | SPIR-V Compute Shader Bytecode Validation (OpTypeTensor) |
| 4448 | retirada | — | Multi-Threaded Workgroup Dispatch (vkCmdDispatch 3D Grid) |
| 4449 | retirada | — | General Matrix Multiply (GEMM) 2D Tiled Tensor Acceleration |
| 4450 | retirada | — | FP16 Half-Precision SIMD Tensor Multiplication Engine |
| 4451 | retirada | — | Convolution 2D Layer Compute Shader Execution Pipeline |
| 4453 | retirada | — | Host-to-Device Zero-Copy Shared Memory Tensor Buffer Passing |
| 4466 | retirada | — | TPM 2.0 TCG Command Response Buffer (CRB) MMIO Mapping (0xFED40000) |
| 4469 | retirada | — | TPM2_Seal Secret Key Binding to Platform State Policy |
| 4470 | retirada | — | TPM2_Unseal Cryptographic Key Recovery for LUKS2 RootFS |
| 4476 | retirada | — | SMB 3.1.1 Protocol Negotiation and Dialect Handshake (Port 445) |
| 4478 | retirada | — | AES-128-GCM Transparent SMB Payload Encryption |
| 4480 | retirada | — | USB4 / Thunderbolt 4 PCIe Tunneling Router Initialization (40 Gbps) |
| 4481 | retirada | — | External PCIe eGPU Hotplug Event Notification and BAR Assignment |
| 4492 | retirada | — | Portix Desktop High-Performance 60 FPS Wayland Surface |
| 4508 | retirada | — | Text-to-Speech (TTS) Speech Synthesizer Queue |
| 4510 | retirada | — | Screen Reader Focus Tracking across Wayland Surfaces |
| 4516 | retirada | — | Heterogeneous Partition Scanner (NTFS, EXT4, FAT32) |
| 4546 | retirada | — | Transparent Huge Pages (THP) 2MB Mapping |
| 4547 | retirada | — | Massive 1GB HugePages Continuous Allocation |
| 4548 | retirada | — | CR4.PCID Process Context Identifier Tracking |
| 4549 | retirada | — | Selective INVPCID Invalidation without Full TLB Flush |
| 4554 | retirada | — | AVX2/AVX-512 SIMD Vectorized Checksum Acceleration |
| 4556 | `SIN-SUSTRATO (T-125)` | — | DRM/KMS Primary Connector Detection (eDP & HDMI) |
| 4558 | retirada | — | Variable Refresh Rate (VRR / FreeSync / G-Sync) State |
| 4560 | `SIN-SUSTRATO (T-125)` | — | Primary and Hardware Cursor Plane PlaneType Multiplexing |
| 4569 | retirada | — | 64-Bit GTT Physical Address Remapping for GPU Buffers |
| 4570 | retirada | — | GPU Command DMA Ring Buffer Packet Submission |
| 4573 | retirada | — | Asynchronous CPU-GPU Fence Signaling without Spinlock |
| 4584 | retirada | — | Fluid 144+ FPS Animation Spring Physics Interpolation |
| 4592 | retirada | — | System Tray Status Indicators (Wi-Fi 6E, BT 5.4, Battery) |
| 4601 | retirada | — | Portix-Term 240 FPS Direct GPU Frame Dispatch |
| 4607 | retirada | — | RAM Breakdown: Anonymous, PageCache, THP 2MB/1GB and ZSwap |
| 4608 | retirada | — | Dedicated GPU VRAM and DMA Ring Buffer Utilization |
| 4609 | retirada | — | Interactive Process Table CFS Priority Nice Adjustment |
| 4616 | retirada | — | Web-Engine GPU Composite Layers on DRM/KMS |
| 4621 | retirada | — | AOMedia AV1 Main 10-bit Stream Parsing |
| 4622 | retirada | — | Google VP9 Profile 2 4K HDR Zero-Copy Decoding |
| 4623 | retirada | — | Video Surface DRM/KMS Overlay Plane Synchronization |
| 4627 | retirada | — | Laptop Lid Closed Event Sub-0.2W Power Drain Cap |
| 4634 | retirada | — | Dynamic Battery Drain Telemetry and Smart Conservation |
| 4636 | retirada | — | Portix-Box OCI Container Manifest Deserialization |
| 4637 | `SIN-SUSTRATO (T-201)` | — | Shared-Kernel Namespaces Isolation (PID, Mount, Net, IPC, UTS) |
| 4638 | `SIN-SUSTRATO (T-201)` | — | cgroups v2 Hierarchical CPU and Memory Hard Caps |
| 4639 | `SIN-SUSTRATO (T-201)` | — | Virtual Ethernet Pair (veth) and Private Bridge Networking |
| 4640 | retirada | — | Instantaneous Container Cold Start (<25ms Overhead) |
| 4642 | `SIN-SUSTRATO (T-079)` | — | Seccomp-BPF Syscall Filter Enforcement on Ring-3 Apps |
| 4649 | retirada | — | Dual DisplayPort 2.1 UHBR20 & HDMI 2.1 FRL6 Link Training |
| 4651 | retirada | — | Input Latency Reduction (<1ms) Direct Frame Submission |
| 4656 | retirada | — | HDR10 10-Bit Dynamic Range Framebuffer Allocation |
| 4661 | retirada | — | DualSense Wireless Bluetooth & USB HID Driver Initialization |
| 4663 | retirada | — | Voice Coil Haptic Feedback Actuator Frequency Modulation |
| 4664 | retirada | — | Xbox Wireless Controller Bluetooth Low Latency Protocol |
| 4670 | retirada | — | Thunderbolt 4 / USB4 40 Gbps PCIe Tunnel Negotiation |
| 4671 | retirada | — | Multi-Function Hub DisplayPort Alt-Mode Hot-Plug Event |
| 4673 | retirada | — | Integrated Gigabit Ethernet Realtek/Intel Dock Link State |
| 4674 | retirada | — | CUPS/IPP Everywhere Driverless Network Printer Discovery |
| 4686 | retirada | — | Full Disk Encryption Sealed to TPM 2.0 PCRs 0 to 7 |
| 4687 | retirada | — | Transparent Hardware TPM2_Unseal Key Derivation (AES-XTS-256) |
| 4692 | retirada | — | Hardware Microphone Active Access Virtual LED Telemetry |
| 4693 | retirada | — | USB/MIPI Camera Stream Privacy Guard & Visual Portix-Bar LED |
| 4706 | retirada | — | Docker-Compatible CLI Interface (pbox run/ps/stop/logs) |
| 4709 | `SIN-SUSTRATO (T-201)` | — | Dedicated cgroups v2 Memory & CPU Hard Limits per Service |
| 4710 | retirada | — | Ephemeral OverlayFS Container Storage Layers Unmount & Cleanup |
| 4712 | retirada | — | Multi-Container Bridge Network Inter-Service Resolution |
| 4714 | retirada | — | Graceful SIGTERM Container Shutdown Traps and Resource Release |
| 4716 | retirada | — | GPU-Accelerated Terminal Split-Screen Matrix (NxM Multiplexing) |
| 4718 | retirada | — | Sub-Millisecond Input Latency on Multi-Pane Workloads (240 FPS) |
| 4728 | retirada | — | Unified Extensible Firmware Interface (UEFI) ESP Slot Partitioning |
| 4739 | retirada | — | Zero-Packet-Drop Roaming (802.11r) Between Access Points |
| 4747 | `SIN-SUSTRATO (T-201)` | — | clone3 Direct Insertion into cgroups v2 Hierarchy (CLONE_INTO_CGROUP) |
| 4759 | retirada | — | Direct Proton / Wine Synchronization Primitive Interception |
| 4761 | retirada | — | Shared Futex Hash Table Dynamic Resizing and Bucket Stripping |
| 4762 | `SIN-SUSTRATO (T-155)` | — | Real-time Mutex Priority Inheritance Protocol Enforcement |
| 4766 | `SIN-SUSTRATO (T-195)` | — | io_uring_setup Submission and Completion Queue Rings (SQ/CQ) |
| 4770 | retirada | — | Netlink Sockets (AF_NETLINK) Route and Interface Query Emulation |
| 4774 | `SIN-SUSTRATO (T-125)` | — | /sys/class/drm Hardware Connector and Mode Introspection |
| 4777 | retirada | — | Running Average Power Limit (RAPL 0x611) Exact Milliwatt Telemetry |
| 4783 | retirada | — | Unplugged Extreme Battery Conservative Frequency Throttling |
| 4792 | retirada | — | Seamless Desktop Transition between Tiling and Floating Wayland Compositors |
| 4793 | retirada | — | Enterprise Level Confidentiality Sealed via Hardware TPM 2.0 PCRs |
| 4797 | retirada | — | Firefox Gecko & SpiderMonkey JIT Canvas Binding Parity |
| 4798 | retirada | — | Content Decryption Module (CDM) Widevine DRM L1/L3 Hardware Ring |
| 4799 | retirada | — | WebGPU WGSL Compute Shaders Hardware Dispatch |
| 4801 | retirada | — | Multi-Process Tab Isolation with Landlock & Seccomp Sandbox |
| 4804 | retirada | — | Touch and Trackpad Smooth Pinch-to-Zoom Inertial Gestures in Web |
| 4810 | retirada | — | Portix-Store Integrated Graphical Catalog & Category Filters |
| 4817 | retirada | — | MediaTek MT7922 & Realtek RTL8852 Wireless Chipsets Autodetect |
| 4819 | retirada | — | Bluetooth 5.4 Low Energy Audio with High-Efficiency LC3 Codec |
| 4821 | retirada | — | Sub-120ms Instant Wake from Sleep on Laptop Lid Open |
| 4824 | retirada | — | Active Thermal Fan Profile with 0 dB Fan Stop Under 50C |
| 4826 | retirada | — | NVIDIA GeForce RTX 30/40/50 Open GPU Kernel Modules Integration |
| 4827 | retirada | — | AMD Radeon RX 7000/8000 RDNA 3/4 Native DRM/KMS Driver |
| 4829 | retirada | — | Variable Refresh Rate (VRR FreeSync & G-Sync) Timing Pipeline |
| 4830 | retirada | — | HDR10 SMPTE ST 2084 PQ Curve & BT.2020 Color Calibration |
| 4832 | retirada | — | Portix-GameMode Direct Scanout Bypass (0.68ms Input Latency) |
| 4833 | retirada | — | Intelligent Hybrid P-Core Priority & E-Core Background Pinning |
| 4834 | retirada | — | Sony DualSense Wireless Adaptive Triggers & Haptic Modulation |
| 4838 | retirada | — | Thunderbolt 4 / USB4 40Gbps PCIe Tunnel & Dual DP Alt-Mode Hotplug |
| 4839 | retirada | — | USB-PD (Power Delivery) 100W Smart Contract Negotiation |
| 4840 | retirada | — | Driverless Printing with CUPS / IPP Everywhere (AirPrint & Mopria) |
| 4842 | retirada | — | Driverless USB Video Class (UVC) Webcam Capture Zero-Latency DMA |
| 4846 | retirada | — | Native Docker & Podman CLI Integration without Heavy VMs |
| 4847 | retirada | — | Docker Compose Microservices Multi-Container Orchestration |
| 4848 | retirada | — | Zero-Overhead Portix-FS Container Subvolume File I/O |
| 4849 | retirada | — | Official Rust Toolchain (rustup, cargo, clippy, rustfmt) |
| 4860 | `SIN-SUSTRATO (T-009)` | — | Hardware Watchdog Auto-Rollback to Prior Slot after 2 Boot Failures |
| 4876 | retirada | — | Hardware TPM 2.0 PCR0-7 Binding for Transparent AES-XTS-256 Decryption |
| 4877 | retirada | — | Hardware Tamper Detection with Immediate Rejection on Altered Firmware |
| 4879 | retirada | — | Hardware Privacy Sensor Indicators (Camera / Microphone Active LEDs) |
| 4880 | retirada | — | Interactive Process-Based Packet Filter Firewall with User Prompts |
| 4883 | retirada | — | Post-Quantum Hybrid Cryptography (ML-KEM-768 & Dilithium) Session Handshakes |
| 4884 | retirada | — | Automated Enterprise Fleet Provisioning with Signed Attestation |

## Revisión de las retiradas (después de la certificación)

El usuario decidió el 2026-11-28 que siete de las 276 retiradas vuelvan con dueño:

| TEST | Ahora |
|---|---|
| 3384 | `SIN-SUSTRATO (T-203)`: el driver xHCI lee la velocidad de PORTSC, pero ninguna prueba lo ejecuta con un dispositivo |
| 3693 | `SIN-SUSTRATO (T-203)`: el driver xHCI hace la transferencia de control por EP0, pero ninguna prueba lo ejecuta con un dispositivo |
| 3696 | `SIN-SUSTRATO (T-203)`: no hay driver HID USB |
| 4546 | `SIN-SUSTRATO (T-204)`: los procesos solo tienen páginas de 4 KB |
| 4547 | `SIN-SUSTRATO (T-204)`: ídem, 1 GB |
| 4609 | `SIN-SUSTRATO (T-155)`: el planificador no aplica el nice |
| 4126 | `PENDIENTE`: `portix-wl` escucha en `/tmp/wayland-0`; la prueba nombra `/run/user/1000/wayland-0` |

Ahora `verificar_sin_sustrato.py` da `[PASS] 576 pruebas SIN-SUSTRATO, todas con un ticket abierto`. Fuera del cómputo quedan 2194: PENDIENTE 1400, SIN-SUSTRATO 576 y RESUMEN-DE-EPOCA 219. El total certificado sigue en 3143.
