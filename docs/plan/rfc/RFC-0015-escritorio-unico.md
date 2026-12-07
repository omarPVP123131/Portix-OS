# RFC-0015 · Escritorio único `portix-wm` y núcleo con solo consola de texto

- **Estado:** Aprobada (revisada el 2026-11-28: la justificación pasa de «modelo Linux» a la arquitectura híbrida de RFC-0002: escritorio en Ring 3, reiniciable)
- **Etapa:** producto (después de B, propuesta de RFC-0003)
- **Depende de:** RFC-0002
- **Tickets:** T-111, T-112, T-113
- **Sustituye / absorbe:** §1 bis de `PENDIENTES.md`; `ESCRITORIO.md` y `UI.md` siguen como referencia

## Decisión vigente

`portix-wm` es el único escritorio, lanzado por `init`; el núcleo conserva solo una consola de
texto (arranque, recuperación, `install`) con `Ctrl+Alt+F1`/`F2`. Antes, `portix-wm` necesita pty,
un editor que guarde y acceso a recuperación.

## Revisión (2026-11-28)

Sacar el escritorio del núcleo encaja con cualquier respuesta de RFC-0002 pregunta 2. Lo que se
revisa es solo la justificación «modelo Linux».
