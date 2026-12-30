# T-298 — Bucle de 20 arranques: sin reproducción en este entorno (2026-12-30)

## Veredicto

Veinte arranques seguidos con el arnés local llegaron al prompt con la raíz
correcta (`/dev/sda3`) y el PID 1 registrado: **ningún cuelgue y ningún
degradado de arranque** en la VM principal. El criterio del ticket («el
arranque llega al prompt con la raíz correcta en 20 arranques seguidos con el
arnés local») se cumple en este entorno (sandbox Linux, TCG puro sin
`/dev/kvm`).

El síntoma **no reprodujo aquí**. Los dos casos originales se observaron el
2026-12-29 en el entorno local original durante la validación de T-275; si el
síntoma depende de ese entorno (carga, sistema de ficheros, hardware virtual
visible), queda para ese entorno. En esta sesión no hubo cuelgue que congelar
por QMP.

## Síntoma original

Dos casos en unas 25 pasadas de la sección T1 el 2026-12-29 (ninguno en CI con
KVM):

1. CPU 0 girando en `acquire_vfs_read` con las interrupciones apagadas tras el
   GRANT del netdrv relanzado, sin llegar al prompt.
2. Modo degradado con la raíz ext2 tomada de `/dev/sdb1`, sin `/bin/init`
   (ATA: «ningún drive detectado»).

Distinto de la carrera de `laps_idle` de T-275.

## Método

- Bucle de 20 pasadas con el suelo mínimo válido de secciones,
  `--only 'real http ingest,t-029,t1 y t-001'` (el orden de `runner.py` exige
  ingest → T-029 → T1), con la topología completa de la suite: drive IDE raíz,
  NVMe/AHCI/USB de silicio, discos de prueba T-090/T-209/GPT, red e1000
  (user-net con hostfwd) y 2 vCPU.
- Clasificación por pasada desde el log serie guardado: raíz montada con
  `origen=/dev/sda3` **y** `init process PID=1 registered`. El
  `[DEGRADED MODE]` deliberado de T-001 (arranque sin raíz) no cuenta: pasa en
  las 20 pasadas.
- `rc=1` en todas las pasadas por diseño de `--only` (exit 1 forzado en modo
  parcial) y por artefactos locales ajenos al arranque (debugfs de L2/L2b en el
  sandbox; destellos de timing E3c/T-026 bajo carga).

## Fases (el método del arnés cambió durante el bucle; la topología del invitado, no)

| Pasadas | Imagen raíz | Degradado | Arranques anidados | Aceleración / backing | Duración por pasada |
|---|---|---|---|---|---|
| 1–7 | Copia privada (`copy_sparse` + fsync) en `pruebas/run` | Copia completa del original | Sí (4 boots) | TCG, backing en JuiceFS | 5m37–25m41 |
| 8 | `snapshot=on` de QEMU (overlay en disco local) | `copy_sparse` | Sí | TCG, backing JuiceFS | 2m39 |
| 9–11 | Snapshot | Clon CoW `copy_file_range` | Sí | TCG, backing JuiceFS | 2m11–2m13 |
| 12–13 | Snapshot | Omitido con los anidados | No (`PORTIX_SKIP_NESTED_BOOTS=1`) | TCG, backing JuiceFS | 1m44–1m58 |
| 14–20 | Snapshot | Omitido | No | `tcg-mt` + backing local en `/var/tmp` | ~68–72 s |

Pasadas extra de perfilado A/B (no cuentan en las 20; todas con arranque
correcto): `tcg-mt` 119 s, backing local 76 s, ambos 67 s; con omisión L2 en
snapshot 76 s; con `tb-size=256` 69 s y 65 s (115/115 checks en verde en ambas;
`tb-size` se revirtió por neutro frente al ruido de carga).

Memoria del bucle, en orden: la 3 tardó ~20 min, la 5 ~26 min y la 7 ~20 min
(con `irq0_lost`/E3c según la carga); la 6 se atascó ~25 min **antes** de
lanzar QEMU, copiando la imagen (proceso en estado D, `folio_wait_bit_common`);
la 9 del primer intento de bucle rápido se atascó en la copia degradada sobre
JuiceFS con la VM principal ya terminada y en verde, se abortó y se repitió ya
con clon CoW. En todos los atascos largos el runner estaba en estado D en
E/S del anfitrión y, cuando la VM corría, QEMU consumía ~0 % de CPU: la firma
es del host (JuiceFS), no del invitado. La lectura secuencial medida en
JuiceFS fue ~89 MB/s en los tramos buenos; los atascos fueron de
latencia/metadatos.

## Caveats

- Entorno de esta sesión: 2 núcleos compartidos (carga media 4–6, con proxies
  de la infraestructura), repositorio sobre JuiceFS, sin KVM. El entorno donde
  se observó el síntoma el 2026-12-29 puede diferir.
- En las fases con snapshot, las comprobaciones L2 del anfitrión no podían
  leer lo escrito por el invitado (vive en el overlay temporal); desde
  `3bf51c1` se omiten en ese modo. No afectan a la clasificación de arranque,
  que es por serie.
- La fase 14–20 usa TCG con hilo por vCPU (`tcg-mt`); las anteriores, TCG con
  dos vCPU entrelazadas en un hilo. El entrelazado difiere entre fases; no hubo
  cuelgue en ninguna.
- Los logs serie completos (~150 KB por pasada) no se versionan; la
  clasificación pasada a pasada es el resumen verificable de esta evidencia.

## Cambios del arnés que deja esta tanda (apagados por defecto; la certificación no los activa)

- `c7f52e2` — `PORTIX_IMG_SNAPSHOT=1`: sin copia de 2,1 GB por pasada.
- `d2ef7b9` — Clon CoW `copy_file_range` para la imagen degradada en snapshot.
- `4c4005e` — `PORTIX_SKIP_NESTED_BOOTS=1`: omite los arranques anidados del
  cierre en desarrollo local.
- `4884000` — `PORTIX_ACCEL=tcg-mt`: TCG con un hilo por vCPU.
- `3bf51c1` — En snapshot se omiten las comprobaciones L2 del anfitrión.

Con ellas, la pasada de referencia del bucle bajó de 6–25 min a ~70 s; el
suelo restante es cómputo del invitado bajo TCG y la carga del sandbox.
