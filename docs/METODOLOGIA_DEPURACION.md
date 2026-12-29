# Metodologia de trabajo y depuracion de Portix

> **Estado:** vigente · **Depende de:** [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md) · **Revisado:** `c60afd4`

> Escrito el 2026-11-16, a partir de las sesiones de depuracion de entonces. Fija COMO se depura y certifica en este
> proyecto para reducir el tiempo de ciclo sin perder rigor. Nacio de la
> revision de las sesiones de depuracion largas (familia de deadlocks,
> DEFECTO-24, certificacion del Hito 2): casi todo el tiempo perdido no fue
> depurar, fue **diagnosticar mal, esperar sin evidencia y repetir trabajo**.

---

## 1. Los patrones que costaron tiempo (y su contramedida)

| Incidente real | Tiempo perdido | Causa | Contramedida |
|---|---|---|---|
| DEFECTO-24 v1-v3: tres parches al sintoma (timeouts, re-difusion, lineas base) antes del diagnostico real (el conjunto de espera incluia al AP emisor) | ~3 corridas largas | Hipotesis sin prediccion falsable | Regla de los 2 intentos (seccion 3) |
| Corrida v14 «Cannot allocate memory» | 1 corrida + forensia | Falso lead: era el HOST, no el invitado | Clasificar la capa primero (seccion 3) |
| La demo mato el QEMU de la sonda v20 (hostfwd compartidos) | ~40 min de compilacion | Recursos compartidos sin preflight | Checklist de preflight (seccion 4) |
| Disco lleno durante la demo | paradas y limpiezas | Sin control de espacio por corrida | Checklist de preflight |
| Silencios de 355 s parecidos a un colgado (T-024) | dudas y sondeos manuales | El silencio no era observable | Presupuesto de silencio (seccion 5) |
| Re-aprender rutas de QMP, offsets y `nm` a mano en cada sesion | decenas de minutos | Forensia ad-hoc sin estandarizar | `scripts/forensics.py` (seccion 6) |
| `read(2 GB)` para buscar strings (MemoryError) | 1 intento muerto | Herramienta mal elegida | Franela de herramientas (seccion 6) |

---

## 2. Principios

1. **Evidencia antes que hipotesis.** Nada se diagnostica sin un dato medido
   (contador, registro, log con marca). «Creo que X» se traduce siempre en
   «voy a medir X con Y».
2. **Un cambio por corrida.** Cada corrida larga cambia UNA cosa. Dos cambios
   = resultado no interpretable.
3. **El bucle mas pequeno primero.** Nada de 2 h de sonda para probar algo que
   un arranque manual de 2 min reproduce. La sonda larga CONFIRMA, no explora.
4. **Hacer observable el silencio.** Todo proceso largo lleva latido
   (corazon, contador o sonda de pausa): «no imprime» no es «no trabaja».
5. **Clasificar la capa antes de buscar la causa.** Host / arnes (runner) /
   invitado / sonda. Un fallo del host se parece a un fallo del nucleo.
6. **Toda espera tiene presupuesto.** Ningun `wait` sin deadline concreto y
   documentado; si se agota, el diagnostico (no el silencio) es el resultado.
7. **Cada defecto es un documento vivo versionado** (DEFECTO-XX vN): que se
   observo, que se hipotetizo, que se cambio, que se midio. Un «vN» nuevo por
   intento; nunca reescribir el vN-1.
8. **Anclas historicas.** Commits pequenos y con el razonamiento en el
   mensaje. Nunca reescribir historial: el futuro se compara contra anclas.

---

## 3. Flujo estandar de depuracion

```
1. PREFLIGHT (checklist de la seccion 4)
2. CAPTURAR  (scripts/forensics.py + log del arnes)   -> artefacto fechado
3. CLASIFICAR (host / arnes / invitado / sonda)
4. HIPOTESIS CON PREDICCION FALSABLE
   («si es X, vere Y en Z dentro de N segundos»)
5. CAMBIO MINIMO + corrida corta (buclereproduccion pequeno)
6. MEDIR contra la prediccion
   - cumple -> cerrar: commit + defecto doc + evidencia
   - no cumple -> volver a 3 con el dato nuevo
7. REGLA DE LOS 2 INTENTOS: si 2 corridas no mueven la metrica,
   se abandona la hipotesis ACTUAL y se re-diagnostica desde el paso 2
   (fue el error de DEFECTO-24 v1-v3: parchear el sintoma tres veces)
```

La **prediccion falsable** es lo que separa depurar de probar a ciegas: si no
se puede decir que dato la refutaria, la hipotesis todavia no esta lista.

---

## 4. Checklist de preflight (30 segundos)

- [ ] `df -h /home/user`: al menos 5 GB libres si habra copias de imagen.
- [ ] `ps aux | grep qemu-system`: ninguna QEMU ajena en marcha (los runners
      comparten hostfwd fijos y se matan entre si: v20 murio asi).
- [ ] Imagen de trabajo respaldada si contiene algo no regenerable.
- [ ] `build.py --no-run` reciente o imagen clavada con kernel conocido
      (anotar el commit del kernel en el log de la corrida).
- [ ] Log de la corrida con nombre versionado (`sonda_vNN_*.log`),
      `--json-out`/copia al terminar.
- [ ] Espacio para la evidencia: logs y screendumps salen en la misma corrida.

---

## 5. Presupuestos de silencio y de espera

Todo paso largo declara dos numeros en el codigo de la sonda:

- **plazo (timeout):** cuanto maximo puede tardar antes de declarar fallo.
- **presupuesto de silencio:** cuanto puede estar sin imprimir sin que sea
  anomalo (el patron T-024: `[T024-PAUSE]` / `[T024-PAUSE-END]` con la
  medicion de canales durante la pausa: bytes, pipe, pila del lector, QMP y
  reloj).

Referencias medidas en este proyecto (TCG, host modesto):

| Operacion | Plazo usado | Observado |
|---|---|---|
| `pkg install` local | 180 s | 2-3 s |
| `pkg deb-add` (red real) | 500 s | 57-62 s |
| `pkg install musl-dev` (222 ficheros en ext2) | 420 s | 5 s |
| compilacion base (build.sh) | 600 s | ~2 min |
| compilacion ecosistema (build_ecosystem.sh) | 7200 s | >34 min y sigue |
| silencio de compilador en TCG | - | hasta 355 s sin imprimir |

Un silencio dentro del presupuesto NO se toca. Un silencio que lo rebasa
dispara forensia (seccion 6), no un reinicio a ciegas.

---

## 6. Herramientas estandar

| Herramienta | Para que |
|---|---|
| `scripts/forensics.py` | Volcado estandar en un comando: estado QEMU, CPUs con RIP/RSP/CR3, nucleos, ticks, contadores de shootdown TLB por CPU y tabla de procesos con estado y kstack. Escribe un informe fechado para adjuntar al defecto. |
| `scripts/safe_qmp.py` | Consultas QMP puntuales con plazo. |
| `nm kernel/target/x86_64-portix/release/kernel` | Simbolos del kernel ACTUAL (los enmanglados de Rust los resuelve forensics.py; `/tmp/syms.txt` es historia). |
| `grep -a` / `python3` con `errors='replace'` | Logs mixtos texto/binario. Jamas `open(img).read()` completo. |
| Screendump QMP (`capture_png`) | Evidencia visual: se genera en la misma corrida que la prueba. |
| `build/dist/kernel.elf` (release: `kernel.elf.xz`) | (2.1.0) Nucleo con tablas de lineas: `addr2line -f -C -e kernel.elf 0xffffffff8012abcd` traduce el RIP de un `#PF` o panico a funcion y linea; `gdb kernel.elf` + `qemu ... -s -S` para depurar en vivo. |
| `dmesg [N\|-g TEXTO]`, `/var/log/dmesg` | (2.1.0) Registro del nucleo desde el propio sistema, sin cable serie: anillo de 128 KiB en la consola del núcleo; se guarda en `/var/log/dmesg` al llegar a PID 1. |
| `debug on\|off`, `/etc/portix/debug` | (2.1.0) Trazas detalladas en caliente o desde el arranque (si el fichero existe en la raiz). |
| `scripts/ci_boot.py [--case img-uefi]` | (2.1.0) Arranque real de img/ISO x BIOS/UEFI con el log serie en `build/logs/arranque-<caso>.log`; lo mismo que ejecuta la CI. |
| `scripts/fuzz_syscalls.py [--minutes N] [--seed S]` | (T-225) Fuzzer de syscalls: arranca la imagen, lanza `portix-fuzz` en modo estrés (hilos con llamadas aleatorias y uno que desmapea) y vuelve a arrancar tras cada parada hasta agotar el tiempo. Cada parada (pánico, cuelgue, fin de QEMU) sale con su firma, la semilla y la ronda; el informe va a `build/logs/fuzz-informe.json` y el log serie de cada arranque a `build/logs/fuzz-<n>.log`. |

**Reproducir una parada del fuzzer.** El informe da la semilla de la ronda que paró (la línea
`[PORTIX-FUZZ-ROUND] n=… semilla=…` del log serie). Dentro del sistema,
`portix-fuzz --seed <semilla> --rounds 1` repite esa ronda: la secuencia de llamadas sale solo de
la semilla (la línea `[PORTIX-FUZZ-STOP]` ya trae la orden completa). La semilla fija las
llamadas y sus argumentos, no el entrelazado entre hilos: lo que depende de él puede necesitar
varias repeticiones. El pánico dice qué syscall estaba en curso (`syscall:
nativa|linux N pid= cpu=`). Cada parada distinta es un ticket, con una prueba que falle antes del
arreglo (como las fases 4 y 5 de `portix-fuzz`, T-240 y T-241).

Regla: **toda sesion de depuracion empieza con `forensics.py`** y su informe
es el primer artefacto del defecto. Si algo nuevo se repite dos veces a mano,
se automatiza en el script.

---

## 7. Evidencia y cierre

Un defecto se da por cerrado cuando:

1. Existe una corrida donde la metrica elegida cambio como predijo la
   hipotesis (no «ya no falla»: eso puede ser azar).
2. El commit describe causa, cambio y medicion.
3. El documento DEFECTO-XX lleva su version nueva con el resultado.
4. La regresion se cubre en la suite (o queda como prueba manual documentada
   en `docs/plan/TICKETS.md`).

Lo que no se pudo reproducir NO se cierra: se archiva con las evidencias
recolectadas y la hipotesis pendiente (el caso de la suite 73a en T-024).

---

## 8. Trabajo en paralelo (corridas largas)

Las corridas largas (sondas de 1-2 h) se lanzan en segundo plano y el turno
se aprovecha para tareas que NO comparten recursos con ellas: documentacion,
revision de evidencia, preparacion de paquetes. Nunca al mismo tiempo:

- otra QEMU del mismo runner (hostfwd fijos, se matan entre si);
- trabajos que llenen el disco (copias de imagen de 2 GB);
- recompilaciones del kernel de la imagen que la sonda esta usando.
