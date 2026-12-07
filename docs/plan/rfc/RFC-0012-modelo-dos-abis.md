# RFC-0012 · Modelo de dos ABI: un solo sistema para el usuario

- **Estado:** Aprobada, a revisar (aprobada antes en `MODELO_DOS_ABIS.md`; revisar con RFC-0002 y RFC-0009)
- **Etapa:** A (personalidad, RFC-0005) y F (armonía)
- **Depende de:** RFC-0002
- **Tickets:** T-058, T-118, T-119, T-120, T-121
- **Sustituye / absorbe:** `docs/MODELO_DOS_ABIS.md` (se absorbe íntegro con T-052)

## Decisión vigente (resumen)

Partes A y B de `MODELO_DOS_ABIS.md`: el usuario ve un solo sistema (un nombre, un programa;
una terminal; una forma de instalar; errores legibles). Cada proceso tiene una personalidad
fijada en `execve`. Una puerta por personalidad. Núcleo común. Árbol `/portix` y *merged /usr*.
Pruebas de armonía (§9). Reglas de rendimiento (§6).

## Por qué «a revisar»

- §5.1 «una sola representación interna, **con la semántica de Linux**» puede chocar con
  RFC-0002/0008 (objetos propios, Linux como capa). Propuesta: «representación interna propia;
  la semántica de Linux se garantiza en la frontera».
- §6.1-3 «la ABI nativa tiene que ganarse el sitio»: lo concreta la RFC-0009.

## Pregunta para el usuario

¿Cambiamos §5.1 como se propone?
