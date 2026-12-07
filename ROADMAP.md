# Portix OS: hoja de ruta

Resumen para leer en un minuto. **La fuente es el [plan maestro](docs/plan/PLAN_MAESTRO.md)**; si
este resumen y el plan no coinciden, manda el plan y este documento está mal (RFC-0011). Aquí no hay
cifras de certificación: el último total y su run de la CI están en el [`CHANGELOG.md`](CHANGELOG.md).

**Versión publicada:** 2.1.1 · **en desarrollo:** 2.2.0 · **etapa en curso:** 0 (plan y documentación).
Después sigue la A.

## Etapas

Cada etapa se cierra estabilizada: suite completa certificada, fuzzer sin paradas (desde que exista)
y línea base sin retrocesos ([RFC-0003](docs/plan/rfc/RFC-0003-orden-de-trabajo.md)).

| Etapa | Qué | Versión |
|---|---|---|
| **0. Plan** | Plan maestro, RFC, tickets y documentación en orden | 2.2.0 |
| **A. Cerrar agujeros** | Llamadas privilegiadas solo para root, ABI por proceso en modo `vigilar`, aleatoriedad criptográfica | 2.2.0 |
| **B. Sin paradas** | Copias de memoria de usuario recuperables, `UserPtr`, ningún pánico alcanzable desde usuario, fuzzer en la CI | 2.3.0 |
| **C. Protecciones** | SMEP, SMAP, UMIP, W^X, guardas de pila, ASLR, siempre activas donde la CPU lo necesite; línea base rehecha con todo activo; solo módulos firmados | 2.4.0 |
| **D. Optimización por diseño** | Descriptor → fichero abierto → inodo, cerrojo por VMA, modelo propio de reclamación, fin del cerrojo grande, diseño de componentes intercambiables | 2.5.0 |
| **E. Lo propio** | ABI nativa nueva (primero permisos por recurso), aislar por defecto lo que no viene del sistema, drivers en Ring 3 reemplazables en caliente con copias A/B; se retira la ABI nativa vieja | 3.0.0 |
| **F. Estabilizar a fondo** | Las dos ABI en armonía, LTP, otras distribuciones, hardware físico | la menor siguiente |
| **Producto** | Escritorio único, DOOM, perfiles, escritorios de Linux | empieza al cerrar B |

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
