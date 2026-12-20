# T-076 · Parte 2: los nombres de `kernel/src/syscall/` en inglés

RFC-0026 §2 y §4. Segunda y última parte de T-076: los nombres del código de `syscall/` pasan al inglés
según el [glosario](../../GLOSARIO_CODIGO.md). Los comentarios, las trazas y los textos siguen en
español. La parte 1 ([L1-particion.md](L1-particion.md)) partió `syscall/mod.rs` sin renombrar nada.
El método es el de T-261 ([L2-nombres.md](../t261/L2-nombres.md)).

## Antes

- `syscall/` tenía 557 entradas en `scripts/deuda_nombres.txt`, contadas por `scripts/code_order.py`
  con el léxico y el glosario. Por ejemplo `ultima_syscall`, `resolver_con_cwd`, `ExecCandidato`,
  `Credencial`, `SUENOS` o `perfil_exec::sumar`, y ocho ficheros de submódulo con nombre en español:
  `cerrojos.rs`, `sueno.rs`, `robusta.rs`, `raiz.rs`, `acceso_proceso.rs`, `montaje.rs`,
  `vm_remoto.rs` y `perfil_exec.rs`.
- La deuda de nombres tenía 10 820 entradas en total (tras la parte 1).

## Cambio

**Qué se renombra.** Se clasificó cada nombre según dónde se define y dónde se usa (713 nombres):

| Grupo | Nombres | Qué se hace |
|---|---|---|
| Definidos en `syscall/` (función, tipo, constante, estático, módulo, campo, variante) y locales sin ambigüedad | 456: 88 usados también fuera y el resto solo dentro | Se renombran en `syscall/` y en cada sitio de fuera que los nombra |
| Locales de `syscall/` con un nombre que también se usa para otra cosa | 120: 97 ambiguos y 23 que son de otra zona pero también locales en `syscall/` (`ruta`, `nombre`, `estado`…) | Solo como variable local: nunca tras `.` o `::` ni delante de `::` |
| Definidos fuera de `syscall/` (`asignar_marco_usuario`, `existe_fs`, `soltar_todo`, `MontajeDispositivo`…) | 158 | No se tocan: son de otras zonas (T-262 … T-266) |
| Nombres de la ABI de Linux (`EPOLL_CTL_DEL`, `ssi_signo`) | 2 | No se tocan: el glosario deja la ABI como en Linux |

En diez funciones el nombre general ya estaba en uso (por ejemplo `ruta` → `path` en `sys_execve`,
que ya tiene un `path`). Ahí se usa otro nombre solo para esa función: `resolved_path`, `abs_path`,
`current_path`, `usage_now`, `resolved_target`, `pending_signals`, `arg_value`, `signal_number`,
`sigval` y `notify_target`. Tras eso, ninguna función tiene dos nombres viejos que acaben en el mismo
ni un nombre nuevo que choque con uno que ya existía.

Algunos pares:

| Antes | Después |
|---|---|
| `ultima_syscall` | `last_syscall` |
| `resolver_con_cwd` | `resolve_with_cwd` |
| `ExecCandidato`, `exec_frame_valido` | `ExecCandidate`, `is_exec_frame_valid` |
| `reanudar_en_usuario` (también en `arch/isr.asm`) | `resume_in_user` |
| `Credencial`, `permiso_ejecutar`, `permiso_padre` | `Credential`, `may_execute`, `may_write_parent` |
| `NodoStat::Hecho`, `stat_un_nodo` | `StatNode::Done`, `stat_one_node` |
| `SUENOS`, `MMAP_PERFIL` | `SLEEPS`, `MMAP_PROFILE` |
| `futex::retirar`, `futex::poner_listo` | `futex::withdraw`, `futex::set_ready` |
| `cerrojos::Cerrojo`, `retener_ofd`, `al_cerrar` | `file_locks::Lock`, `retain_ofd`, `on_close` |
| `perfil_exec::sumar`, `MARCA_ZOMBI`, `FALLOS_PAGINA` | `exec_profile::add`, `ZOMBIE_MARK`, `PAGE_FAULTS` |
| `raiz::raiz_relativa_a`, `robusta::al_morir`, `montaje::motivo_de` | `root::root_relative_to`, `robust_list::on_death`, `mount::reason_of` |

Ficheros: `cerrojos.rs` → `file_locks.rs`, `sueno.rs` → `sleep.rs`, `robusta.rs` → `robust_list.rs`,
`raiz.rs` → `root.rs`, `acceso_proceso.rs` → `process_access.rs`, `montaje.rs` → `mount.rs`,
`vm_remoto.rs` → `remote_vm.rs` y `perfil_exec.rs` → `exec_profile.rs` (con `git mv`).

**Cómo se renombra:**

- **Dentro de `syscall/`** se cambia cada ficha de código por su nombre nuevo. Las posiciones las da
  `code_order.strip_rust`, que deja en blanco los comentarios y los literales, así que ni las cadenas ni
  las trazas cambian.
- **Fuera de `syscall/`** no se reemplaza en todo el árbol. Se compila el núcleo y cada error «no se
  encuentra `x`» se arregla en su fila y columna: 94 fichas en 20 ficheros `.rs` (`procfs.rs`,
  `elf.rs`, `process/fork.rs`, `process/fd.rs`, `ui/terminal_r3.rs`…), más la etiqueta `extern` y la
  llamada de `arch/isr.asm` a `resume_in_user`.
- **Se deshacen los cambios que nombraban cosas de otras zonas.** Si el compilador no encuentra un
  nombre nuevo dentro de `syscall/`, ese nombre era de fuera y vuelve al viejo. Por ejemplo
  `ata::perfil::sumar`, `bloques::buscar`, `shared_pages::contiene` o `marcos::estadisticas`.
- **Campos y variantes de tipos de `syscall/`** que se saltaron por ir tras `.` o `::`
  (`Cerrojo::dueno`, `NodoStat::Hecho`, los campos del estado de `syslog`) los señala el compilador y
  pasan al nombre nuevo.
- **Comentarios.** 63 citas entre comillas invertidas de un nombre renombrado apuntan al nombre nuevo
  (por ejemplo «`set_ready`»). Las rutas `syscall/montaje.rs` y `syscall::cerrojos` de los comentarios,
  `docs/STORAGE.md` y RFC-0025 apuntan al fichero nuevo. Los documentos históricos y las evidencias no
  se tocan.

**Pruebas del anfitrión.** Tres pruebas buscan trozos de código de `syscall/` o llevan un arnés con
sus nombres, y siguen al código:

- `test_t033_exec_frame_host` (`is_exec_frame_valid`);
- `test_t033_exec_rollback_host` (`ExecCandidate { cr3, stack }`);
- `test_t033_tlb_reclamation`: 26 trozos.

**Deudas:**

- `deuda_nombres.txt`: 10 820 → 10 250 entradas (`--actualizar-deuda`), en 382 ficheros. Las claves de
  los ocho ficheros renombrados se pasaron antes a su ruta nueva, así que no entra nada nuevo.
- Siguen en `syscall/` 46 nombres en español. Todos son de otras zonas (`mem/`, `arch/`,
  `drivers/storage/`, `vfs`) o de la ABI de Linux.
- `deuda_safety.txt` sigue con 652 entradas y `verificar_reglas` pasa: ningún bloque nuevo.
- `deuda_tamano.txt` sigue con 36 ficheros. En `syscall/` ninguno pasa de 800 líneas.

## Prueba

- **Literales:** se comparan los literales de cadena de todos los `.rs` de `kernel/src` con `01e509c`.
  Son 7 265 y todos iguales, así que las trazas no pueden cambiar.
- **Finales de línea:** `git diff --stat` da lo mismo con y sin `--ignore-cr-at-eol`.
- **Compilación y comprobaciones:**
  - `cargo check` del núcleo (`#![deny(warnings)]`), también la variante desechable
    (`--cfg portix_tlb_fault_test`), y `scripts/build.py --no-run` completo.
  - `check_repo.py` (RC=0), `clippy_safety.py`, `verificar_reglas.py` y `code_order.py` en verde.
- **Suite en QEMU:** `--trozo base` en local (ver Resultado). La suite completa la certifica la CI de
  este commit (`[suite completa]`).

## Resultado

- `syscall/` usa nombres en inglés en todo lo que define y en sus locales.
- Ningún fichero de `syscall/` pasa de 800 líneas; el mayor es `mmap.rs`, con 751.
- `--trozo base` de esta parte en local, con build completa: **187/187/0**, igual que la parte 1.
- La parte 1 quedó certificada con la suite completa en la CI: **3293/3293/0**, run 50570553129,
  `01e509c`.
- Suite completa de esta parte en la CI: **3293/3293/0**, run 50572654860, `f17f643`, con todos los
  jobs en verde al primer intento. T-076 queda hecho.
