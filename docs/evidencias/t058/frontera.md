# T-058 · Personalidad por proceso y frontera de ABI en modo `watch`

RFC-0005 (aprobada, etapa A, empezando en `watch`) y RFC-0012 §2, §3 y §9.5 (prueba de armonía 5).

> **Nombres (T-288).** Los modos se llamaban `vigilar` y `estricto` hasta T-282; hoy son `watch` y
> `strict`. La clave `AbiCruces:` de `/proc/<pid>/status` es `AbiCrossings:` y el rótulo
> `[T058-FRONTERA-PASS]` es `[T058-BORDER-PASS]` desde T-288. Los registros de la serie de abajo son
> los de `e5ba5ad` y conservan los nombres de entonces.

## Qué había

La ABI se elegía en cada syscall por la instrucción: `int 0x80` iba a la tabla nativa y
`syscall` a la de Linux. Un binario de Linux que ejecutara `int 0x80` llegaba a las llamadas
nativas sin que nadie lo notara (en Linux, `int 0x80` desde 64 bits es la ABI de 32 bits). Y todo
nativo cruzaba al terminar: `portix-rt` salía por `syscall` 231 (`exit_group` de Linux), porque
la tabla nativa no tenía `exit_group` (el 231 nativo es `SHMAT`, T-207).

## Qué hay

| Pieza | Dónde |
|---|---|
| Personalidad `portix`/`linux` por proceso (`abi`, `abi_warned`, `abi_crossings`) | `kernel/src/process/types.rs` |
| La da el ELF: nota `PT_NOTE` «Portix», tipo 1, `u32` con la versión de la ABI nativa; sin ella, `linux` | `kernel/src/elf.rs` (`parse_elf`), `syscall/abi_gate.rs` (`portix_note_version`) |
| Una nota más nueva que la ABI del núcleo (`ABI_VERSION` = 1): `execve` da `ENOEXEC` y la carga inicial se niega | `syscall/exec.rs`, `elf.rs` |
| `execve` la fija (y vuelve a armar el aviso); `fork` y `clone` la heredan, el aviso no | `syscall/exec.rs`, `process/fork.rs`, `process/thread.rs`, `process/create.rs` |
| La frontera: cada puerta compara la personalidad del proceso de la CPU con la suya | `syscall/portix/dispatch.rs`, `syscall/linux/dispatch.rs` → `abi_gate::check` |
| Modo `watch` (de partida): se permite y se cuenta. Modo `strict`: `-ENOSYS`. En los dos, un aviso en dmesg por proceso (y por imagen: `execve` lo rearma) | `syscall/abi_gate.rs` |
| El modo: `/etc/portix/abi` al montar la raíz; `/proc/sys/portix/abi` en caliente (sólo root escribe) | `abi_gate::apply_config_file` (desde `dmesg::aplicar_interruptor`), `procfs` |
| Visible: `Abi:` y `AbiCrossings:` en `/proc/<pid>/status`, columna ABI en la pestaña de procesos del Monitor, sección «Frontera» en `/proc/abi` (modo, cruces y rechazos por puerta, procesos, los 8 últimos) | `procfs/content.rs`, `portix-wm/src/window.rs`, `system/autocomprobacion.rs` |
| `exit_group` nativo (354): un nativo ya no cruza para terminar | `syscall/numbers.rs`, `portix-rt` (`SYS_EXIT_GROUP`) |
| La nota la ponen el `linker.ld` del userland (delante, en el segmento de sólo lectura de `.rodata`: sin página de más), `portix-cc` (PT_NOTE dentro de su único PT_LOAD; cabecera de 120 a 200 bytes) y `mkhello.py` (el ELF de respaldo del núcleo) | `userland/linker.ld`, `userland/bin/portix-cc/src/{codegen,main}.rs`, `scripts/mkhello.py` |
| La build se niega a meter en la imagen un nativo sin la nota | `scripts/portix_note.py`, llamado desde `build.py` |

Coste en la puerta (RFC-0012 §6.1-2): `current_strict()` (la pista de ranura por CPU de
`percpu`) y la comparación de un byte. Todo lo demás (contadores, aviso, lista) está en una
función `#[cold]` que sólo corre al cruzar.

### Desviaciones del texto de la RFC

- **No hay línea de arranque en Portix**, así que `abi=watch` no tiene dónde ir. El modo se
  fija con `/etc/portix/abi` (que RFC-0012 §3 ya nombra) y se cambia en caliente en
  `/proc/sys/portix/abi`. Hoy `watch` es el modo por defecto, así que nada lo necesita aún.
- El aviso sale una vez por proceso **y por imagen**: un hijo de `fork` que cruza antes de su
  `execve` y vuelve a cruzar después deja dos líneas (son dos programas distintos).
- RFC-0012 §5.3 (programa e intérprete con la misma personalidad, si no `ENOEXEC`) queda fuera:
  los nativos son estáticos y ningún intérprete dinámico lleva hoy la nota.

## Prueba

`abi-linux frontera` (nuevo, `userland/bin/abi-linux/src/border.rs`) escribe en `/tmp` dos ELF
mínimos hechos a mano y los lanza con fork+execve:

- `/tmp/frontera-linux`, sin nota (personalidad `linux`): pide su pid por `syscall` y por
  `int 0x80` y sale por `syscall` con 0 si coinciden y 1 si `int 0x80` dio `-ENOSYS`;
- `/tmp/frontera-nueva`, con la nota pidiendo la ABI 65535: `execve` tiene que dar `ENOEXEC`.

| Paso | Modo | Quién | Se espera | Visto |
|---|---|---|---|---|
| a | watch | este nativo, `syscall` 39 | su pid; `Abi: portix`, `AbiCrossings: 1` | pasa |
| b | watch | ELF de Linux, `int 0x80` | sale 0 | pasa |
| e | watch | ELF con nota ABI 65535 | `execve` = `-ENOEXEC` | pasa |
| c | strict | hijo nativo, `syscall` 39 | `-ENOSYS` | pasa |
| d | strict | ELF de Linux, `int 0x80` | sale 1 (`-ENOSYS`) | pasa |

La suite (`scripts/border_check.py`, +3, `ESPERADAS` 3302 → 3305): el veredicto
`[T058-BORDER-PASS]`, los cuatro avisos de dmesg con su pid, puerta, resultado y modo, y
`/proc/abi` de vuelta en `watch` con los cruces y al menos un rechazo en cada puerta.

`scripts/test_t058_border_host.py` (anfitrión): `portix_note_version` extraída del núcleo con
un arnés de `#[test]` (nota sola, detrás de la de GNU, de otro tipo, otro nombre o cortada), las
tres fuentes de la nota dan los mismos 24 bytes, la comprobación de la build y las decisiones de
`border_check.py`.

### En local

`--solo "Ring-3 ELF Binary Loader"` con TCG: 168/171, las 3 nuevas en verde (los 3 fallos son los
de cierre con `debugfs` de siempre en una suite parcial). Avisos de la serie en esa pasada:

```
[ABI] aviso: pid=213 (abi-linux) personalidad portix uso la puerta syscall (nr 39): permitida (modo vigilar)
[ABI] aviso: pid=214 (abi-linux) personalidad portix uso la puerta syscall (nr 117): permitida (modo vigilar)
[ABI] aviso: pid=215 (abi-linux) personalidad portix uso la puerta syscall (nr 117): permitida (modo vigilar)
[ABI] aviso: pid=216 (abi-linux) personalidad portix uso la puerta syscall (nr 39): permitida (modo vigilar)
[ABI] aviso: pid=217 (/bin/abi-linux) personalidad portix uso la puerta syscall (nr 39): permitida (modo vigilar)
[ABI] aviso: pid=220 (abi-linux) personalidad portix uso la puerta syscall (nr 39): permitida (modo vigilar)
[ABI] aviso: pid=221 (/tmp/frontera-li) personalidad linux uso la puerta int 0x80 (nr 2): permitida (modo vigilar)
[ABI] aviso: pid=223 (abi-linux) personalidad portix uso la puerta syscall (nr 39): ENOSYS (modo estricto)
[ABI] aviso: pid=224 (/tmp/frontera-li) personalidad linux uso la puerta int 0x80 (nr 2): ENOSYS (modo estricto)
[ABI] aviso: pid=225 (vdso-check) personalidad portix uso la puerta syscall (nr 228): permitida (modo vigilar)
```

## Datos para decidir `strict` (RFC-0005: se pregunta antes)

En esa pasada sólo cruzan programas de prueba que ejercitan a propósito la ABI de Linux desde
un binario nativo: `abi-linux`, `vdso-check` (y, en otras secciones, `test_posix`,
`portix-bench` y `portix-fuzz` usan también `syscall`). Ninguno de los nativos del sistema que
corren en esa sección (init y los de `/bin` que lanza) deja aviso desde que `exit_group` tiene
número nativo. El recuento de la suite entera queda en `/proc/abi` de cada pasada de la CI.
Antes de `strict` esos programas de prueba tendrían que separarse en un binario por
personalidad.

## Certificación

Suite completa en la CI: **3305/3305/0**, run 50712189578, `e5ba5ad`, con todos los jobs en verde. La frontera sigue en `watch`; el paso a `strict` espera la decisión del usuario (RFC-0005).
