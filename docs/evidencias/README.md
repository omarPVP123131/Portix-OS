# Evidencias

Evidencia que respalda las mediciones citadas en los documentos vigentes:
salidas de la CI, registros de serie, capturas y notas de sesión.

## Cómo se ordena

- `tNNN/` — la evidencia de un ticket, con su número. Una carpeta puede
  guardar más que texto: capturas PNG, registros `.log` o notas `.txt` según
  lo que se midió en esa sesión.
- `t257-t258/` — evidencia compartida de dos tickets trabajados en un lote.
- El resto son lotes o temas: `b203/`, `cert-3860/`, `changelog/`,
  `ecosistema-gui-linux/`, `escritorio/`, `fechas/`, `hito2-fase-c/`,
  `informe-iso/`, `lote-t170/`.

## Reglas

1. **No se reescribe.** Esto es la foto de lo medido en su día. Si una medida
   se repite y sale otra cifra, la entrada nueva va en el ticket o en el
   registro de cambios y cita la carpeta anterior si hace falta.
2. **Sin carpeta no hay cifra.** Toda afirmación medible de un documento
   vigente debería poder rastrearse hasta una carpeta de aquí o hasta una
   ejecución de la CI.
3. No se publica en el sitio web (ver `../.mintignore`); se lee en GitHub.
