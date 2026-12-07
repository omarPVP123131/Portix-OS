# RFC-0012 · Modelo de dos ABI: un solo sistema para el usuario

- **Estado:** Aprobada (revisada el 2026-11-28: §5.1 pasa a «semántica propia por dentro; la de Linux se garantiza en la frontera»). §6 lo concreta RFC-0009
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

## Decisiones

- **2026-11-28 · §5.1 cambia** de «una sola representación interna, con la semántica de Linux» a
  **«una sola representación interna con semántica propia; la semántica de Linux se garantiza en
  la frontera»**. La capa de Linux traduce y es la que responde de que los programas vean
  exactamente lo que esperan; por dentro mandan los objetos y reglas de RFC-0008. El texto absorbido
  de `MODELO_DOS_ABIS.md` (T-052) se copia ya con este cambio.

## Pregunta para el usuario

Ninguna abierta (§6, la ABI nativa, se decide en RFC-0009).
