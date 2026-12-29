# Portix OS: hoja de ruta

Resumen para leer en un minuto. **La fuente es el [plan maestro](docs/plan/PLAN_MAESTRO.md)**; si
este resumen y el plan no coinciden, manda el plan y este documento está mal (RFC-0011). Aquí no hay
cifras de certificación: el último total y su run de la CI están en el [`CHANGELOG.md`](CHANGELOG.md).

**Versión publicada:** 2.1.1 · **en desarrollo:** 2.2.0 · **etapa en curso:** 0 (solo tres fallos intermitentes bajo CI/TCG). También está en curso la R (orden del código, desde el 2026-12-19, antes que A–F y el producto). La A cerró con la suite completa en verde; sigue la B.

## Etapas

Cada etapa se cierra estabilizada: suite completa certificada, fuzzer sin paradas (desde que exista)
y línea base sin retrocesos ([RFC-0003](docs/plan/rfc/RFC-0003-orden-de-trabajo.md)).

| Etapa | Qué | Versión |
|---|---|---|
| **0. Plan** | Plan maestro, RFC, tickets y documentación en orden | 2.2.0 |
| **A. Cerrar agujeros** | Llamadas privilegiadas solo para root, frontera `strict` por defecto desde T-283, aleatoriedad criptográfica | 2.2.0 (cerrada) |
| **B. Sin paradas** | Copias de memoria de usuario recuperables, `UserPtr`, ningún pánico alcanzable desde usuario, fuzzer en la CI | 2.3.0 |
| **C. Protecciones** | SMEP, SMAP, UMIP, W^X, guardas de pila, ASLR, siempre activas donde la CPU lo necesite; línea base rehecha con todo activo; solo módulos firmados | 2.4.0 |
| **D. Optimización por diseño** | Descriptor → fichero abierto → inodo, cerrojo por VMA, modelo propio de reclamación, fin del cerrojo grande, diseño de componentes intercambiables | 2.5.0 |
| **E. Lo propio** | ABI nativa nueva (primero permisos por recurso), aislar por defecto lo que no viene del sistema, drivers en Ring 3 reemplazables en caliente con copias A/B; se retira la ABI nativa vieja | 3.0.0 |
| **F. Estabilizar a fondo** | Las dos ABI en armonía, LTP, otras distribuciones, hardware físico | la menor siguiente |
| **R. Orden del código** | Nombres del código en inglés, ficheros partidos por responsabilidad, comprobadores de nombres y tamaño; después, adelantar la arquitectura | 2.2.0 (en curso, antes que A–F y el producto) |
| **Producto** | Escritorio único, DOOM, perfiles, escritorios de Linux | empieza al cerrar B (T-297 adelantado el 2026-12-29) |

Las versiones siguen SemVer con un significado fijo. Un freno automático impide subir la menor con
tickets de la etapa sin terminar ([`docs/VERSIONADO.md`](docs/VERSIONADO.md), RFC-0003). Las
versiones ya publicadas no se renumeran.

## Dónde mirar

| Para saber… | Mira |
|---|---|
| Qué se decidió y por qué | [Plan maestro §5](docs/plan/PLAN_MAESTRO.md) y la RFC correspondiente |
| Qué falta en cada etapa | [`docs/plan/TICKETS.md`](docs/plan/TICKETS.md) |
| Qué se hizo, versión a versión | [`CHANGELOG.md`](CHANGELOG.md) |
| El roadmap anterior por versiones (v2.1.1–v2.6.0) | El historial de git de este fichero; su contenido vivo pasó al plan con T-052 y T-053 |
