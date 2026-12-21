# T-280 · Nombres de fichero y de directorio en inglés

RFC-0026. Petición del usuario del 2026-12-20: la convención de idioma vale también para los nombres de
fichero, y el código en español que aparezca lleva ticket y se cambia.

## Antes

- `scripts/code_order.py` miraba solo los identificadores. Un fichero nuevo podía llamarse en español
  sin que nada fallara.
- Así entró `scripts/test_t058_frontera_host.py` con T-058 (`e5ba5ad`).

## Cambio

- **`code_order.py`** mira también el nombre de cada fichero de código y el de sus directorios. No
  cuentan la zona (`kernel/`, `scripts/` …) ni la extensión.
  - Usa el mismo léxico y el glosario que para los identificadores.
  - Suma cinco palabras compuestas que el léxico no trae: `autocomprobacion`, `forensia`,
    `prerequisitos`, `reintentos` y `topologias`. No van al léxico porque harían fallar identificadores
    ya congelados con otra forma.
- **Deuda congelada en `scripts/file_name_debt.txt`.** Había 204 ficheros con nombre en español:
  - 190 en `scripts/`;
  - 6 en el núcleo;
  - el resto en el userland.
  La deuda solo baja (`--actualizar-deuda`). Falla un fichero nuevo, o uno renombrado, con una palabra
  en español en su nombre o en el de sus directorios.
- **Renombrado:** `test_t058_frontera_host.py` pasa a `test_t058_border_host.py`.
- **Glosario:** `util` entra en las palabras permitidas, porque es la abreviatura inglesa de *utility*.
  La deuda de nombres baja de 7 303 a 7 295.
- **Tickets:** los tickets de zona abiertos (T-266, T-269 … T-272) vacían también su parte de la deuda.
  T-281 se ocupa de `userland/c_linux/` y `userland/linux-gui/`, que no estaban en ninguna zona.

## Prueba

- `scripts/test_code_order.py` trae 3 pruebas nuevas:
  - las palabras de una ruta, incluidas las permitidas y las compuestas;
  - un fichero nuevo en español falla y uno congelado pasa;
  - un fichero renombrado a otro nombre en español falla, y renombrado al inglés pasa.
- El árbol real pasa.
- `check_repo.py`: «Todas las comprobaciones rápidas del repositorio».

## Certificación

Suite completa en la CI: **3305/3305/0**, run 50717139169, `1d84278`, con todos los jobs en verde.
