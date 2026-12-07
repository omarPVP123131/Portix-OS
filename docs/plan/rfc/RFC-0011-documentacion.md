# RFC-0011 · Documentación: una fuente de verdad

- **Estado:** En discusión
- **Etapa:** 0
- **Depende de:** RFC-0001
- **Tickets:** T-052, T-053, T-054, T-055
- **Sustituye / absorbe:** el punto «Documentación» de «Mantenimiento continuo» del ROADMAP y `PENDIENTES.md` línea 107

## Problema

Ver [`AUDITORIA_DOCUMENTACION.md`](../AUDITORIA_DOCUMENTACION.md), con siete causas medidas:
diarios mezclados con referencia, datos copiados en 14+ sitios, decisiones que no se
propagan, sin cabecera de estado, texto aspiracional, comprobaciones solo de forma y fechas desfasadas.

## Propuesta

1. **Estructura:**
   - `docs/plan/`: plan maestro, RFC, tickets y auditorías.
   - `docs/` raíz: solo referencia vigente.
   - `docs/historico/`: archivo, con nota que apunta al plan.
   - `docs/evidencias/`: lo que ya hay.
2. **Destino de cada documento:** la tabla de la auditoría, §2.
3. **Reglas** (auditoría §3): una fuente de verdad por dato; cabecera de estado obligatoria;
   sin diarios de sesión como documentos; cambiar una RFC obliga a corregir los documentos
   afectados en el mismo commit; `check_repo.py` comprueba datos; fechas con el calendario del usuario.
4. **`docs/estado.json`** con la versión, el total certificado y su run; `readme.md`, el sitio
   y el ROADMAP lo leen o lo comprueban.
5. **Sitio público:** solo referencia vigente, el plan maestro y las RFC.

## Preguntas para el usuario

1. ¿Apruebas la tabla de destino de la auditoría (§2) tal cual, o quieres conservar alguno como vigente?
2. `readme.md`: ¿se reescribe corto (qué es Portix, cómo probarlo, estado) y lo histórico
   («Novedades de v2.1.0…») va al CHANGELOG?
3. ¿Los documentos archivados se mueven (cambian las rutas y los enlaces) o se quedan en su
   sitio con un aviso arriba?

## Criterio de aceptación

Ningún documento vigente contradice al plan maestro; `check_repo.py` falla si la versión o
el total no coinciden con `estado.json` o si un ticket no tiene RFC.
