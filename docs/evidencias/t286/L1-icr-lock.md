# T-286 · Bloqueo mutuo entre `ICR_LOCK` y el cerrojo grande con dos CPU

Hallado al medir para T-273 (RFC-0026 §6). El perfil KVM de la CI (`scripts/kvm_profile.py`) se quedaba
300 s «SIN TERMINAR» en la carga `pipe_cross_no_poll`, y todas las cargas siguientes fallaban a los
10,1 s porque la consola ya no respondía. Por eso la CI nunca tuvo las cifras `[ESCALA]`. Pasaba igual
desde la 2.2.0-alpha.18 (las runs 50597789680, 50717139169, 50863370789, 50928932957 y 50939394230), así
que no lo trajo ningún cambio reciente.

## Reproducción sin KVM

QEMU con TCG y dos CPU, imagen de `2b59859`:

```
run sh -c 'echo 0 > /proc/sys/portix/pipe_poll_us && /bin/portix-bench pipe 5 cross'
```

Con el sondeo a 0, la ida y vuelta en la misma CPU (`pipe 200`) terminaba en 0,4 s (366 700 ciclos),
pero `pipe 5 cross` (padre en la CPU 0 e hijo en la CPU 1) no terminaba nunca. La redirección hay
que escribirla dentro de `run sh -c '…'`: la consola no redirige por sí misma.

## Diagnóstico

Se muestrearon el RIP de cada CPU por el monitor de QEMU (`info registers -a`) y la pila de cada una
(`x /600gx $rsp`, con `addr2line` sobre `build/dist/kernel.elf`). Dos cuelgues, con los papeles
cambiados:

| | CPU que gira en `ICR_LOCK` | CPU que gira en el cerrojo grande |
|---|---|---|
| 1.º | CPU 0: `pipe_wake_readers` (`process/pipe.rs:288`) → `notify_reschedule` → `send_ipi` (`ipi.rs:138`) | CPU 1: `bkl::acquire` (`arch/bkl.rs:59`), con IF=1 |
| 2.º | CPU 1: `sys_write` → `pipe_wake_readers` → `send_ipi`, RFLAGS=0x297 | CPU 0: `pselect6` → `select_common` → `wait_hlt_preemptible` → `bkl::reacquire` |

La CPU que gira en `ICR_LOCK` tiene el cerrojo grande (escribe en la tubería dentro de la syscall), y
la otra lo espera. Pero ninguna de las dos pilas tiene a nadie dentro de `send_ipi` con `ICR_LOCK`
tomado: quien lo tiene es un proceso que **no está corriendo**.

**Causa.** `send_ipi` y `broadcast_ipi` tomaban `ICR_LOCK` con `lock()`, que no cierra las
interrupciones. `wait_hlt_preemptible` (`process/scheduler/wake.rs:200`) suelta el cerrojo grande, pone
`preempt_ok` y llama a `resend_pending_reschedule`, que se manda a sí misma la IPI de replanificar con
`send_ipi`. Si se llega con IF=1, la IPI entra en cuanto se escribe el ICR, **antes** de soltar
`ICR_LOCK`. Su manejador, con `preempt_ok` puesto, cambia de proceso. El proceso que se va se lleva
el cerrojo, y el siguiente `send_ipi` de cualquier CPU gira para siempre. Si esa CPU tiene el cerrojo
grande, la otra también se queda girando en `bkl::acquire`, y nadie vuelve a ejecutar al proceso que
tiene `ICR_LOCK`. Con el sondeo de 100 µs el lector casi nunca llega a dormir, así que la ventana
casi no se abría. Con el sondeo a 0, en cada ida y vuelta.

## Cambio

`arch/smp/ipi.rs`: `with_icr_lock` guarda RFLAGS, cierra IF, toma `ICR_LOCK`, escribe el ICR, suelta
el cerrojo y solo después vuelve a abrir IF si estaba abierto. `send_ipi` y `broadcast_ipi` pasan por
ahí. Dentro de la sección ya no entra ninguna interrupción en esta CPU, así que no hay cambio de
proceso ni reentrada. La IPI que la CPU se manda a sí misma entra al restaurar IF, con el cerrojo ya
suelto. `boot_ap` (`arch/smp/boot.rs`) se queda igual: corre al arrancar, antes de que haya procesos, y
sus esperas pueden necesitar interrupciones.

`scripts/test_icr_lock_irqsave.py` falla si algún `ICR_LOCK.lock()` del núcleo queda fuera de
`with_icr_lock` o de `boot_ap`, si `with_icr_lock` no cierra IF antes de tomar el cerrojo o si
`send_ipi`/`broadcast_ipi` no pasan por ella. Se probó que falla al volver a poner el `lock()` directo
en `send_ipi`.

## Resultado (TCG, dos CPU)

| Prueba | Antes | Después |
|---|---|---|
| `pipe 5 cross`, sondeo 0 | sin terminar (200 s y 40 s, dos veces) | 0,6 s, 4 486 947 ciclos por ida y vuelta |
| `pipe 200 cross`, sondeo 0 | — | 1,1 s, 4 621 635 ciclos |
| `pipe 200 cross`, sondeo 100 µs | 7 252 941 ciclos (`pipe 5`) | 1,2 s, 5 556 138 ciclos |
| `pipe 200`, misma CPU | 0,4 s, 366 700 ciclos | 0,4 s |
| `kvm_profile.py --load pipe_cross_no_poll` | 300,3 s, SIN TERMINAR | 4,3 s, ok (2000 idas y vueltas) |
| `kvm_profile.py --load pipe_cross` | — | 6,2 s, ok |
| `kvm_profile.py --load scale` | no llegaba (consola muerta) | 23,2 s, ok, con todas las líneas `[ESCALA]` |

La ida y vuelta cruzada sigue costando un tick (`PIT_HZ` = 100) bajo TCG, porque el emulador entrega
tarde la IPI. La cifra que cuenta es la de KVM en la CI, que ahora puede medirse.

## En la CI (KVM)

- **Suite completa:** **3305/3305/0**, run 50953037910, `775e338`. Corrieron 13 jobs y todos pasaron al primer intento.
- **Perfil KVM**, en el job «Construir imágenes». Por primera vez desde la alpha.18 terminan todas las cargas:

  | Carga | Tiempo | Ciclos por ida y vuelta |
  |---|---|---|
  | `pipe_cross_no_poll` | 0,8 s (antes: 300 s, sin terminar) | 518 348 |
  | `pipe_cross` | 0,6 s | 250 634 |
  | `pipe` | — | 18 464 |
  | `pipe_unbatched` | — | 68 199 |

- **Las primeras cifras `[ESCALA]` con KVM** (escala con dos CPU, sin el cerrojo grande frente a con él):
  - `getppid`: ×1,64 frente a ×1,50;
  - `stat`: ×1,56 frente a ×0,99;
  - `abrir_leer`: ×1,19 frente a ×0,76;
  - fallos: ×1,70 frente a ×1,42;
  - `fallos_hilos`: ×1,22 frente a ×1,13, con 4 385 reintentos (4 376 por `pte_ocupado`) en 20 000 fallos.
  - T-273 usa estas cifras (RFC-0026 §6a).

Con esto, T-286 queda hecho.
