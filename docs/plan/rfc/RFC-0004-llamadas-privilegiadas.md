# RFC-0004 · Llamadas privilegiadas de la ABI nativa (urgente)

- **Estado:** Aprobada (2026-12-06: opción a ahora, opción c como diseño final)
- **Etapa:** A
- **Depende de:** RFC-0002; se relaciona con RFC-0005 (frontera) y T-008 (drivers en Ring 3)
- **Tickets:** T-056, T-057, T-139, T-153, T-157
- **Sustituye / absorbe:** — (nueva: el agujero lo encontró la auditoría del núcleo, `DISENO_NUCLEO.md` §2)
- **Creada:** 2026-12-06 (commit `a5db771`) · **Última revisión:** 2026-12-21

## Resumen

Las llamadas nativas de hardware (`BLOCK_READ`, `IOPORT`, `MMAP_DEVICE`…) quedan ya solo para root, y `BLOCK_READ` se retira. El diseño final es una concesión explícita por proceso que ni root tiene sin ella.

## Problema

La ABI nativa (`int 0x80`) tiene seis llamadas que dan acceso directo al hardware y
**no comprueban quién llama** (`kernel/src/syscall/mod.rs`, ~5536–5720):

| Llamada | Qué permite hoy | Única comprobación |
|---|---|---|
| `BLOCK_READ` | leer sectores del disco en crudo, saltándose permisos (`/etc/shadow`, ficheros de otros) | ninguna |
| `IOPORT`/`IOREAD`/`IOWRITE` | E/S de puertos, incluido PCI (0xCF8/0xCFC): reprogramar DMA y escribir en la memoria del núcleo | lista negra de 8 puertos (PIC, PIT, RTC) |
| `MMAP_DEVICE` | mapear memoria física ≥ `0xE000_0000` (LAPIC, IOAPIC, registros de dispositivos) | rango |
| `REG_IRQ` | registrar interrupciones | — |

Como hoy la ABI se elige por instrucción, **cualquier binario de Linux** puede ejecutar
`int 0x80` y usarlas. Está sin probar con un exploit (T-056), pero no hay ninguna
comprobación en el código.

Estas llamadas existen para los drivers en Ring 3 (T-008, rasgo de identidad), así que
quitarlas sin más cierra esa puerta.

## Propuesta (opciones)

| | Qué | A favor | En contra |
|---|---|---|---|
| a | Solo root (euid 0) | 20 líneas, inmediato | root sigue pudiendo tomar el núcleo; es el modelo de Linux (`iopl`) |
| b | Retirarlas; el acceso a disco y hardware solo por ficheros de dispositivo con permisos (`/dev/sda` 0660) | superficie mínima | cierra T-008 hasta tener otra vía |
| c | **Concesión explícita por proceso**: el núcleo (o un supervisor) concede a un proceso concreto un dispositivo concreto (sus puertos, su MMIO, su IRQ, con la IOMMU cuando exista); nadie más, ni root | es el modelo de drivers en Ring 3 y de RFC-0009; root no basta | más trabajo; depende de RFC-0009 |

**Recomendación:** (a) ahora como parche de la etapa A, con la prueba de T-056, y (c) como
diseño final dentro de RFC-0009. `BLOCK_READ`, retirada ya: `/dev/sda` con permisos hace lo mismo.

## Preguntas para el usuario

1. ¿(a) ahora + (c) después, o directamente (b) o (c)?
2. ¿Root debe poder tomar el control del hardware (como en Linux), o ni siquiera root
   sin una concesión explícita?

## Decisiones

- **2026-12-06 · Pregunta 1 → (a) ahora + (c) después.** Etapa A: las seis llamadas exigen euid 0
  y `BLOCK_READ` se retira (T-056, T-057). Etapa E: concesión explícita de un dispositivo a un
  proceso concreto (T-139, dentro de RFC-0009).
- **Pregunta 2** queda contestada por la opción (c): en el diseño final **ni root basta** sin una
  concesión; el «solo root» de la etapa A es transitorio.
- **2026-12-07 · Tras T-056/T-057.** (1) Que los programas gráficos propios necesiten root hasta T-139
  se acepta: no se abre ninguna excepción para el framebuffer. (2) T-139 limita `REG_IRQ` al proceso
  con la concesión de esa IRQ. (3) `current_euid()` devuelve root si no encuentra el proceso
  (`unwrap_or(0)`); se corrige en la etapa A para que falle cerrado (T-153).
- **2026-12-07 · Tras T-103.** `setpriority` no comprueba de quién es el proceso: cualquier usuario
  sube el nice de cualquier otro (solo bajarlo exige root). Se cierra en la etapa A, con prioridad
  P1 y antes de que T-155 haga pesar el nice: sin root, solo procesos con el mismo uid real o
  efectivo (T-157).
- **2026-12-21 · T-139 adelantado (T-273, decisión del usuario).** Pasa a «Listo» y P1 y es el primero de la
  arquitectura (RFC-0026 §6b): cierra que root desvíe las IRQ 1 y 12 de otro proceso, y T-008 lo necesita.
  La decisión pasa por `can_touch_hardware`, que se llama en 7 sitios.

## Estado de la implementación

- **Opción (a), hecha (T-056, T-057).** `REG_IRQ`, `IOPORT`, `IOREAD`, `IOWRITE` y `MMAP_DEVICE` exigen
  euid 0 en cada llamada (`puede_tocar_hardware()` en `kernel/src/syscall/mod.rs`; falla cerrado si no
  hay proceso actual). `BLOCK_READ` devuelve `ENOSYS` para todos y su número queda reservado.
- **La prueba fallaba antes** (`docs/evidencias/t056/antes.txt`): un hijo con uid 1001 leyó el sector 0
  del disco en crudo, registró la IRQ 7, leyó y escribió el puerto 0x80 y mapeó memoria física.
  Ahora la TEST 4943 (nativa) y `abi-linux privilegiadas` (ABI Linux, entrando por `int 0x80`) dan
  `EPERM` en las cinco y `ENOSYS` en `BLOCK_READ`.
- **Consecuencia:** `portix-rt/gfx.rs` mapea el framebuffer con `MMAP_DEVICE`, así que los programas
  gráficos nativos (`portix-wm`) necesitan root hasta T-139 (aceptado el 2026-12-07).
- **Hallazgo:** `REG_IRQ` acepta cualquier pid y las rutas de las IRQ 1 y 12 desvían el teclado y el
  ratón. Ahora solo root puede hacerlo; la concesión de T-139 debe limitarla al proceso concedido.
- **Teclado y ratón globales, hechos (T-171).** `GET_MOUSE` y `POLL_KEY` usan la misma puerta, antes de
  tocar nada: sin root, `GET_MOUSE` da `EPERM` con el búfer intacto y `POLL_KEY` da `EACCES` (-13),
  porque su -1 significa «sin tecla» (decisión del 2026-12-08). Ninguna consume la entrada. La TEST 4966
  fallaba antes: un proceso de uid 1001 leía el puntero y se quedaba la tecla pendiente
  (`docs/evidencias/t171/`). `portix-wm` y `portix-bench` los lanza el núcleo como root.

## Criterio de aceptación

Prueba en la suite: un binario de Linux y un nativo sin privilegios reciben `EPERM`/`ENOSYS`
en las seis llamadas; con la concesión adecuada, el driver de prueba funciona.

## Historial

| Commit | Cambio |
|---|---|
| `a5db771` | plan: plan maestro, 22 RFC, 95 tickets, auditoria de la documentacion y scripts/plan_board.py (RFC-0001) |
| `d2170db` | plan: decisiones del usuario 2026-11-28 (RFC-0002 hibrido, RFC-0003/0004/0005 aprobadas; T-056..T-058 listo… |
| `1fafa88` | plantilla v2 (T-141): ficha, resumen, registro de decisiones e historial; campo «Sustituye / absorbe» |
| `692d524` | T-056 y T-057 hechos: opción (a) aplicada, prueba nativa y de ABI Linux; certificado 3126/3126/0 en la run 47778057457 |
| `89a7477` | T-171 hecho: `GET_MOUSE` (`EPERM`) y `POLL_KEY` (`EACCES`) solo para root, sin consumir la entrada (TEST 4966); certificado 3123/3123/0 en la run 48170174134 |
| `c550e89` (+`29f656e`) | T-153 y T-157 hechos (etapa A): las credenciales fallan cerrado sin proceso actual (`u32::MAX`, nunca root; `fsuid/fsgid` sellan propiedad y no cambian) y `getpriority/setpriority` resuelven `which` por pid/pgid/uid con el permiso por cruce uid/euid completo (TEST 5037, dos usuarios); los `unsafe` reescritos llevan `// SAFETY:` y la deuda baja de 644 a 642; certificado 3332/3332/0 en la run 52401150811 |

Las fechas las da `git log`; los documentos se identifican por commit (RFC-0001, T-055).
