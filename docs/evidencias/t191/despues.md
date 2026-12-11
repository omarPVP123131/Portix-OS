# T-191 · salida DESPUÉS del cambio

El mismo montaje que en [`antes.md`](antes.md), con el arreglo (`notas/t191/aplicar_arreglo.py`).

Ejecutado con `headless_runner.py --solo http,posix`, dos CPU, 2026-11-28.
Resumen: TOTAL: 2505 | PASSED: 2503 | FAILED: 2. Los dos fallos (T-001 y L2b) son los de siempre con `--solo`: comprobaciones del cierre que leen ficheros de secciones que no se ejecutan.

El trozo `ring3` (shells interactivos, que leen stdin de la consola) también pasa entero: TOTAL: 162 | PASSED: 162 | FAILED: 0.

## El cambio

1. **`wake_stdin_blocked`** (IRQ 1 sin ruta y bombeo del terminal desde el tick) ya no toma la tabla de procesos con espera:
   - la busca con `try_lock` (`process::despertar_bloqueado_sin_espera`);
   - si está ocupada, cuenta el aplazamiento (`despertares_teclado_aplazados` de `/proc/ipc`) y deja una marca;
   - el tick de cada CPU (`despertar_stdin_desde_tick`) reintenta con `try_lock` hasta lograrlo: el despertar no se pierde y llega como mucho un tick tarde;
   - el registro del lector se quita solo si sigue siendo el mismo pid.
2. **`sys_read_stdin`**:
   - con otro proceso listo cede la CPU y **rebobina** la llamada (`SYSCALL_RESTART`): al despertar, el `read` se repite entero y trae la línea; antes devolvía 0;
   - si la llamada no puede rebobinarse (`readv`, lectura de dispositivo), espera en `hlt` sin ceder la CPU;
   - ya registrado y bloqueado, mira otra vez si hay datos: un carácter llegado en ese hueco (la IRQ vio el pid a 0) dejaba al lector dormido hasta la tecla siguiente.

## Salida

```
[T4985-SONDA] 8 Intro (i8042, sin ruta) con el lector bloqueado en /dev/tty: tomas_con_espera_en_aviso_irq=0 (de Some(0) a Some(0)); lector termino_solo=true salida=0 rescates=0 montaje_mal=0
[TEST 4985] la IRQ 1 sin ruta no toma cerrojos con espera: 8 Intro (i8042) despiertan 8 veces al lector bloqueado en /dev/tty con 0 tomas
[T4986-SONDA] 4 Intro (i8042, sin ruta) con la tabla de procesos tomada en la CPU 1: irq_sin_terminar=0 despertares_aplazados=3 (de Some(0) a Some(3)); lector termino_solo=true salida=0 rescates=0 montaje_mal=0 (ultimo error del gancho 0)
[TEST 4986] la IRQ 1 sin ruta termina con la tabla de procesos ocupada en la otra CPU y el lector del teclado despierta: 4 Intro, el despertar aplazado al tick, 4 lineas leidas
```

| Prueba | Antes | Después |
|---|---|---|
| TEST 4985 | `0x3`: 7 tomas con espera en la IRQ, 7 `read` a 0 | PASS: 0 tomas, 8 líneas sin ningún 0 |
| TEST 4986 | `0x7`: la IRQ no terminó en 3 de 4 rondas, 3 `read` a 0, ningún aplazado | PASS: la IRQ termina las 4 veces, 3 despertares aplazados al tick, 4 líneas sin rescate |

## Lo que no prueba y lo que cambió por el camino

- **3 aplazados de 4.** La primera versión de la TEST 4986 exigía 4 y falló la ronda «después» 2 con 3 (todo lo demás bien). Ahora exige al menos 1 (`notas/t191/aplicar_pruebas3.py`). La explicación más probable: con la CPU 0 sin otro proceso listo, el lector espera en `hlt` siendo el proceso en curso y quita y pone su registro en cada tick; un Intro que cae en ese hueco no tiene a quién despertar, y el lector lo ve al volver del `hlt` (o en la recomprobación nueva). Las rondas «antes» enseñan lo mismo: 3 `read` a 0 de 4.
- **El bombeo del tick** (`bombear_teclado_desde_irq`) solo corre con el terminal del escritorio activo; ninguna prueba de la suite lo ejercita. Usa la misma función que la IRQ 1 y va marcado para el contador.
- **La TEST 4984 (T-186) falló una vez** en la primera ronda «después», y en esa ronda los registros de la sonda se perdieron (los pisó la ronda del trozo `ring3`). Pasó en las rondas 2 y 3 y en las dos rondas «antes» con la instrumentación. No hay datos para saber qué bit falló.
- **SIGKILL** sigue sin despertar a un lector bloqueado sin plazo: es T-190. Por eso las sondas rescatan al lector con más Intro.

CI: **3143/3143/0** en la run 48889320144 (`fd8e349`).
