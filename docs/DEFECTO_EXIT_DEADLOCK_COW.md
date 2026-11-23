# Defecto: deadlock del path de salida tras COW durante `exit` (bloquea Qt6/ninja)

**Fecha**: 2026-11-23 · **Bloqueante para**: MEDICION 3 (compilar_ecosistema.sh) del Hito 2
**Severidad**: alta — impide completar builds pesados (ninja/make con procesos grandes) dentro del invitado.

## Síntoma

`compilar_ecosistema.sh` completa la fase Qt6 (CMake+Ninja+AUTOMOC, 5 edges, link de
`portix-qt6-studio` con ld correcto) y se queda **colgado para siempre** justo después:
sin `[ECO-BUILD] compilado …`, sin volver a la consola (`[RUN] de vuelta` no aparece),
QEMU al ~10 % de CPU (invitado ocioso, kernel vivo: el spam de RA IPv6 continúa).

## Evidencia (serial, v7 — `docs/evidencias/ecosistema-gui-linux/serial_v7_qt6_hang_ninja.log`)

Final literal de la ejecución del link:

```
[R3] SYS_EXIT called
PROC: exit PID=660 name='/bin/sh' code=0 ...           ← hijos del link salen BIEN
\r[5/5] Linking CXX executable portix-qt6-studio[K     ← status final de ninja
[COW] #PF ... PID=639 '/usr/bin/ninja' ... resuelto    ← COW durante la SALIDA de ninja
[COW] #PF ... PID=639 '/usr/bin/ninja' ... resuelto
[R3] SYS_EXIT called                                   ← ninja llama a exit
                                                       ← ¡¡PROC: exit PID=639 NUNCA LLEGA!!
[IPV6] Router Advertisement ... (solo el temporizador sigue)
```

Todo proceso anterior imprime su pareja `[R3] SYS_EXIT called` → `PROC: exit PID=… code=…`.
El de ninja NO: **el kernel se bloquea dentro del path de exit** (entre la llamada
SYS_EXIT y el reapeo/`PROC: exit`). El padre (sh de `compilar_ecosistema.sh`, esperando
en wait4) cuelga a 0 % CPU para siempre.

## Análisis

- Los 2 fallos `[COW]` justo antes del `SYS_EXIT` son de **ninja en su propia salida**
  (RIP en ld-linux: limpieza de libc/atexit). Si `handle_cow_fault` deja el cerrojo de
  paginación tomado (o toma un cerrojo que el path de exit necesita) en esa situación
  concreta → deadlock. Los exits anteriores (con COW de otros PIDs) funcionaban.
- El sistema NO está muerto: las RAs IPv6 (temporizador/red) siguen imprimiéndose.
- No es disco (ext2 del invitado: 890 MB libres en el momento del cuelgue, comprobado
  montando la copia privada de la run en solo lectura) ni memoria (95K marcos libres).
- Reproducido en dos ejecuciones: v7 (serial completo, evidencia directa de la línea
  `[R3] SYS_EXIT called` sin su `PROC: exit`) y v8 (kernel con las trazas [PILA]/[COW]
  ya suprimidas: mismos síntomas — el flujo de bytes se detiene tras la fase Qt6, QEMU
  al ~10 % de CPU, sin prompt — aunque su serial no llegó a volcarse al matar el proceso;
  su evidencia es `sonda_v8_python_log.txt`). La supresión de trazas no toca la lógica
  de exit ni de COW.

## Repro

1. `python3 scripts/sonda_ecosistema_gui_linux.py --img build/dist/eco_work.img --reuse`
   (imagen = eco_sdk.img + kernel actual; SDKs ya instalados).
2. Esperar al paso 3 (`compilar_ecosistema.sh`): la fase Qt6 completa (hasta `[5/5]`)
   y el run nunca devuelve el prompt.
3. Comprobar el serial: falta `PROC: exit` del PID de ninja tras su `SYS_EXIT`.

## Dónde mirar

- `kernel/src/arch/isr_handlers.rs` — `handle_cow_fault` (cerrojos que toma/libera).
- El path de exit del kernel (donde se imprime `[R3] SYS_EXIT called` y después
  `PROC: exit`): qué cerrojo espera y quién puede retenerlo.
- Relacionado con los pendings conocidos: `posix_spawn: Bad address`, `sin_acuse: 3 TLB`,
  T-027/defecto 24.

## Paliativo mientras tanto

Reintentar el paso 3 (el deadlock es intermitente según el estado de COW del proceso que
sale) o partir la fase Qt6 en builds más pequeños. Ninguno sustituye al fix del kernel.
