# Glosario del código: de los nombres en español a los nombres en inglés

> **Estado:** vigente · **Depende de:** [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md), [RFC-0026](plan/rfc/RFC-0026-orden-del-codigo.md) · **Revisado:** `a14989d`

Fija cómo se traduce cada término al renombrar el código (RFC-0026, etapa R). Así dos zonas no traducen
lo mismo de dos formas. Aplica la regla 12 de RFC-0024: **los nombres del código van en inglés**
(funciones, tipos, variables, constantes, módulos, ficheros de código, *crates* y etiquetas de
ensamblador). **Los comentarios, la documentación y los textos que ve el usuario siguen en español.**

`scripts/code_order.py` (T-260) lee este documento:

- Las palabras de la columna «Español» de «Términos» cuentan como español, además de las de
  `scripts/spanish_words.txt`.
- Las de «Palabras permitidas» no cuentan aunque estén en el léxico.

Un identificador nuevo con una palabra en español hace fallar `check_repo.py`. Los que ya había están
congelados en `scripts/names_debt.txt` y salen cuando su zona se renombra.

## Qué no se traduce

- **Trazas por la serie** y **etiquetas de las comprobaciones** (`[T249-QUEUE-FULL]`, «Escritorio: …»):
  la suite y las sondas las buscan literalmente. Son cadenas y el comprobador no las mira.
- **Textos de pantalla** (consola, menús, ayuda, mensajes de error): RFC-0015.
- *(Ya no.)* Los nombres de programa, las órdenes de la consola y sus subórdenes **sí** pasan al inglés desde
  el 2026-12-21 (T-282, petición del usuario).
- **La ABI**: números de llamada, estructuras de Linux con sus nombres de Linux (`st_ino`, `sa_handler`).
- *(Ya no.)* Las opciones de los guiones del anfitrión, sus valores y las variables de entorno que se les dan
  (`--check`, `--update-debt`, `PORTIX_KEEP_IMG`) **sí** van en inglés desde T-284, sin alias en español.
- **Las evidencias de tickets cerrados**: son históricas.

## Reglas de estilo

- Nombres completos y claros: `buffer_length`, no `buf_len2`; `wait_for_child`, no `esp_hijo`.
- Una función hace una cosa y su nombre la dice con un verbo: `read_block`, `release_frame`.
- Tipos en `CamelCase`, funciones y variables en `snake_case`, constantes en `SCREAMING_SNAKE_CASE`.
- Los predicados empiezan por `is_`, `has_` o `can_` (`es_marco` → `is_frame`).
- Los nombres de pruebas de Python pasan al inglés con su zona. Su texto (el docstring) sigue en español.

## Términos

Cuando un término tiene dos traducciones según el contexto, la columna «Notas» dice cuándo va cada una.

| Español | Inglés | Notas |
|---|---|---|
| abajo, arriba | down, up | teclas de flecha; también `izquierda`/`derecha` → `left`/`right` |
| abortar | abort | |
| abrir | open | |
| aceptar, aceptado | accept | |
| acierto | hit | acierto de caché; el fallo de caché es `miss` |
| activo, activa | active | |
| acuse | ack | acuse de recibo |
| adaptador | adapter | `ramfs_adaptador.rs` → `ramfs_adapter.rs` |
| ahora | now | |
| alcanzable | reachable | el motivo de un destino inalcanzable es `unreach_reason` |
| alimentar | feed | dar bytes a un intérprete (`Vt::feed`) |
| analizar | parse | analizar texto o bytes; «medir» es `measure` |
| anillo | ring | Ring 3 → `ring3` |
| anotar | record | |
| antes | before | |
| anterior | previous | |
| anunciar | announce, report | `anunciar_perdidas` → `report_lost` |
| aplicación | app | `cursor_aplicacion` → `app_cursor`, el modo de cursor de DECCKM |
| arbol | tree | |
| archivo | archive | un .tar o .apk; un fichero suelto es `file` |
| arnés | harness | |
| arrancar, arranque | boot | arrancar un programa es `start` |
| arrastrar, arrastre | drag | arrastrar una ventana con el ratón |
| asignar | allocate | asignar memoria o un marco; asignar un valor es `assign` |
| asistente | wizard | asistente de instalación |
| autocomprobación | self_check | la del arranque (`system/self_check.rs`) |
| aviso | notice | aviso al usuario; aviso de un dispositivo o de una IRQ a un proceso (IPC) es `notification` |
| bandera | flag | |
| barra de tareas | taskbar | |
| barra de título | title bar | en constantes, `TITLE_BAR` |
| binario | binary | |
| bloque | block | |
| bloqueo | blocking | estar bloqueado; un cerrojo es `lock` |
| borrar | delete | borrar un fichero; borrar la pantalla es `clear` |
| botón | button | |
| bucle | loop | |
| buscar | find | `search` cuando recorre un índice |
| cabecera | header | |
| cadena | string | |
| cambio | change | «hubo un cambio» es `changed` |
| campo | field | |
| capacidad | capacity | |
| captura | capture | |
| carga | load | |
| cargar | load | |
| carrera | race | carrera entre CPU |
| ceder, cesión | yield | `Cesion` → `Yielder` |
| celda | cell | |
| cerrar | close | |
| cerrojo | lock | |
| ciclo | cycle | |
| clave | key | |
| cliente | client | |
| codigo, código | code | |
| cola | queue | |
| comando, orden | command | la orden que escribe el usuario |
| comprobar | check | |
| comprobación | check | |
| condición | condition | |
| confirmar | commit | |
| consola | console | |
| contador | counter | |
| contenido | content | |
| controlador | controller | el controlador de un dispositivo |
| copia, copiar | copy | |
| crear | create | |
| crecer | grow | |
| crédito | credit | |
| cuenta | count | cuenta de usuario es `account` |
| cuerpo | body | |
| datos, dato | data | |
| decoración | decoration | marco de ventana dibujado por el servidor o el cliente (xdg-decoration) |
| degradado | degraded | |
| desbordado | overflowed | |
| descarte, descartar | discard | |
| desconocido | unknown | |
| desplazamiento | offset | |
| despertar | wake | |
| después | after | |
| destino | destination | |
| desvío | override | valor que sustituye al normal: `fsuid_override` |
| deuda | debt | |
| diferido | deferred | |
| diferir | defer | |
| dirección | address | dirección de memoria o de red |
| directorio | directory | |
| disco | disk | |
| disponible | available | |
| dispositivo | device | |
| dueño | owner | |
| duplicar | duplicate | |
| ejecutar | execute | `run` para un programa o una prueba |
| eliminar | unlink, remove | en el rasgo `FileSystem`, `unlink` (POSIX) |
| emisor | sender | |
| encontrar, encontrado | find, found | |
| enfocar, foco | focus | la ventana enfocada es `focused` |
| enlace | link | |
| enlazar | link | enlace duro |
| entrada | entry | entrada de una tabla; entrada de datos es `input` |
| entregar | deliver | |
| enviar | send | |
| escribir, escritura | write | |
| escritorio | desktop | |
| espacio | namespace | espacio de nombres de NVMe |
| espera, esperar | wait | |
| esperado | expected | |
| espurio | spurious | |
| estacionar, estacionado | park, parked | |
| estado | state | estado de salida de un proceso es `status` |
| estrés | stress | prueba de estrés |
| etiqueta | label | |
| evento | event | |
| expirar | expire | |
| explicar | explain | |
| fallo | failure | fallo de página es `fault`; fallo de caché es `miss` |
| falla | fails | en nombres de pruebas |
| fase | phase | |
| fecha | date | |
| fichero | file | |
| fijar | pin | fijar a una CPU; fijar un valor es `set` |
| fila | row | |
| fin | end | |
| firma | signature | |
| física | physical | memoria física |
| fuente | source | código fuente; fuente de letra es `font` |
| generación | generation | |
| grande | large | |
| grupo | group | |
| guardar | save | |
| guion | script | |
| hallar | find | |
| heredar | inherit | |
| hijo | child | |
| hilo | thread | |
| huella | fingerprint | |
| hueco | gap | |
| huérfano | orphan | |
| imagen | image | |
| índice | index | |
| informe | report | `InformeVerificacion` → `VerifyReport` |
| inicio | start | |
| insertar | insert | la tecla Supr (`suprimir`) es `DELETE` |
| instalador | installer | |
| instalar | install | |
| intento | attempt | |
| interno | inner | como sufijo, la variante sin cerrojo o sin comprobaciones: `count_ofd_inner` |
| intérprete | interpreter | el `PT_INTERP` de un ELF |
| lanzar | spawn | lanzar un proceso hijo; lanzar el escritorio es `launch` |
| latido | heartbeat | |
| leer, lectura | read | |
| liberar | release | memoria o un marco: `free` |
| libre | free | |
| límite | limit | |
| limpiar | clear | |
| línea | line | |
| lista | list | |
| listo | ready | |
| llamada | call | |
| lote | batch | |
| magia | magic | número mágico de un formato |
| marca, marcar | mark | |
| marco | frame | marco de página o de pila |
| margen | margin | |
| materializar | materialize | dar marco a una página perezosa |
| maximizar, minimizar | maximize, minimize | |
| mayor, menor | major, minor | números de dispositivo |
| medida | measurement | |
| memoria | memory | |
| metadatos | metadata | |
| modo | mode | |
| montaje, montar | mount | |
| montículo | heap | |
| mosaico | tiling | ventanas en mosaico |
| motivo | reason | |
| nivel | level | |
| nodo | node | |
| nombre | name | |
| núcleo | kernel | núcleo de CPU es `core` |
| nuevo | new | |
| objetivo | target | |
| ocioso | idle | |
| olvidar | forget | |
| orden | order | orden de clasificación; la orden del usuario es `command` |
| origen | source | |
| padre | parent | |
| página | page | |
| pantalla | screen | |
| pantalla alterna | alternate screen | la del modo de pantalla completa de un terminal |
| paquete | package | paquete de red es `packet` |
| parte | part | |
| partición | partition | |
| patada | kick | IPI que despierta a una CPU ociosa |
| pendiente | pending | |
| perezoso | lazy | |
| perfil | profile | |
| persistencia | persistence | |
| pestaña | tab | pestaña de la barra de tareas |
| pila | stack | |
| plazo | deadline | |
| prefijo | prefix | |
| preparar | prepare | |
| presente | present | |
| proceso | process | |
| profundidad | depth | |
| propietario | owner | `cambiar_propietario` → `chown` |
| prueba | test | |
| puerto | port | |
| puntero | pointer | |
| punto | point | |
| racha | run | `run_len` |
| rama | branch | |
| rango | range | |
| raíz | root | |
| ranura | slot | |
| rápido, rápida | fast | |
| reabrir | reopen | |
| reanudar | resume | |
| rechazo | rejection | |
| recortar | trim | |
| recuperación | recovery | |
| reenviar, reenviado | resend | |
| registro | log | registro de la CPU es `register` |
| rejilla | grid | |
| relleno, rellenar | fill | |
| renombrar | rename | |
| reproteger | reprotect | |
| resolver | resolve | |
| respaldo | fallback | las copias de respaldo del superbloque de ext2 son `backup` |
| respirar, respiro | breathe, breather | abrir las interrupciones a mitad de un trabajo largo |
| resultado | result | |
| retención | retain | |
| retiro, retirar | retire | retirar un hilo o un líder; quitar de una lista es `remove` |
| reusar | reuse | |
| rodaja | slice | la rodaja de tiempo del planificador |
| romper | break | romper un COW |
| ruta | path | |
| salida | output | salida de un proceso es `exit` |
| saltar | skip | |
| sección | section | |
| sello | stamp | |
| señal | signal | |
| serie | serial | el puerto serie |
| servidor | server | |
| sesión | session | |
| siguiente | next | |
| silencio | silence | |
| simbólico | symbolic | `enlace_simbolico` → `symlink` |
| sincronizar | sync | |
| solapar | overlap | |
| solicitar, solicitado | solicit | el nodo solicitado de NDP es `solicited` (RFC 4861) |
| soltar | release | soltar un cerrojo |
| sonda | probe | |
| sondeo | poll | |
| subir | scroll up | subir la pantalla: `Op::Subir` → `Op::ScrollUp` |
| sucio | dirty | bloque o página por escribir |
| sueño | sleep | |
| suma, sumar | sum | |
| tabla | table | |
| tamaño | size | |
| tarjeta | card | |
| tecla | key | |
| teclado | keyboard | |
| temporizador | timer | |
| texto | text | |
| tiempo | time | |
| tipo | kind | `type` es palabra clave de Rust |
| título | title | |
| toma, tomar | acquire | tomar un cerrojo; sacar lo acumulado es `take` (`take_lines`) |
| tope | cap | |
| trabajador | worker | |
| trabajo | job | |
| trama | frame | trama de red |
| tramo | span | |
| trampolín | trampoline | |
| transferencia | transfer | |
| traza | trace | |
| trozo | chunk | los trozos de la suite |
| truncar | truncate | |
| tubería | pipe | |
| último | last | |
| umbral | threshold | |
| uso | usage | |
| usuario | user | |
| vaciar | drain | vaciar una cola; vaciar un búfer es `flush` |
| vacío | empty | |
| valor | value | |
| vencido | due | `volcar_si_vencido` → `flush_if_due` |
| ventana | window | |
| verbo | verb | verbo de un códec HDA |
| veredicto | verdict | |
| verificar | verify | |
| viejo | old | |
| vigilar, vigilancia | watch | puntos de vigilancia del depurador: *watchpoints* |
| vivo, viva | alive | un proceso que no ha terminado |
| volcar, volcado | flush | escribir a disco lo pendiente |
| vuelta | round | vuelta de un bucle es `iteration` |

## Palabras permitidas

Están en el léxico porque también son palabras del español, pero en el código son otra cosa.
`scripts/code_order.py` no las cuenta:

- Instrucciones y registros de ensamblador: `sal`, `jne`, `nop`, `popa`.
- Siglas y abreviaturas técnicas: `seg`, `cgt`, `prd`, `mty`, `fch`, `hch`, `tdt`, `lpm`, `sres`, `dic`,
  `cel`, `vals`, `algo`, `ver`.
- Constantes de Linux y nombres propios: `sol`, `debian`, `latam` (la distribución de teclado latinoamericana de XKB).
- Palabras inglesas: `cargo`, `compositor` (el de Wayland, como `wl_compositor`), `locales`, `temporal`, `util` (abreviatura de *utility*, como el `kernel/src/util/`
  del núcleo).

## Identificadores permitidos

Nombres enteros que tienen una palabra del léxico pero no están en español:

- `Compositor`: la interfaz `wl_compositor` de Wayland.
- `DosDateTime`: la fecha de MS-DOS en las entradas de FAT.
- `EL_TORITO_DESCRIPTOR_SECTOR`, `ElToritoImages`, `read_el_torito` y `test_patch_bit_writes_el_torito_table`: El Torito, la norma de arranque de los CD (extensión de ISO 9660).
- `EPOLL_CTL_DEL`: la operación de quitar un descriptor de `epoll_ctl` de Linux.
- `FinWait1`, `FinWait2` y `TCP_FLAG_FIN`: los estados FIN-WAIT-1 y FIN-WAIT-2 y la bandera FIN de TCP (RFC 793).
- `sin_family`, `sin_port`, `sin_addr`, `sin_zero` y `sin6_family`, `sin6_port`, `sin6_flowinfo`, `sin6_addr`, `sin6_scope_id`: los campos de `sockaddr_in` y `sockaddr_in6` de Linux.
- `repe`: el prefijo de instrucción REPE de x86 (`repe cmpsb`), en el código NASM.
- `snd_una`: la variable SND.UNA de TCP (RFC 793), el primer byte enviado sin acuse.
- `ssi_signo`: el número de señal de `signalfd_siginfo` de Linux.
- `VecDeque`: la cola doble de `alloc`.
