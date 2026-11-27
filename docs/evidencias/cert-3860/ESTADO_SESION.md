# ESTADO DE SESIÓN — Portix OS (2026-11-25 ~01:20)

## ENTREGADA (Hito 2)
- **DEFECTO-25 CERRADO** (`de62ac6`+`f076e31`): epoll_wait_impl pierde la preparación
  (se marcaba Blocked antes del hlt); fix = patrón inmune de poll_comun (giro Running).
  T7 repro pasa ×60. Doc: `docs/DEFECTO-25_WAKEUPS_PERDIDOS_POLL.md` (con CIERRE).
- **Certificación limpia 3860/3860/0** (veredicto oficial). Evidencia: `/home/user/cert_oficial_3860.log`.
- **PASO 3 del ecosistema COMPLETO** (sonda v22): ECO-BUILD-OK = Qt6/CMake + SDL2/Meson + EGL
  compilados DENTRO de Portix OS. 3a/3b/3c=True. Binarios instalados en la imagen eco_work_v12.img:
  /usr/local/bin/portix-qt6-studio (43080 B), portix-sdl2-studio (36640 B), portix-egl-studio (17048 B).
- **8_gtk4_gl=True** (GTK 4.18.6 + GskGLRenderer + DBus, screenshot).
- Drive carpeta `0AIusRJxYqU2GUk9PVA`: DEFECTO-25 doc = `1WTezxtqSa8N7q_p7EWkTWl7XwErpXlr6`,
  cert log = `1tuRJ7dwpq1B9Y8HCBYKQj9TDHIte581O`.
- Rama `hito2-ecosistema-reintegracion`: `3c42599` → `de62ac6` → `f076e31` → `fa25ef0` → `2cef59e`
  (evidencias). **ETIQUETA v2.0.0** puesta. SIN remote (no hay push).

## PENDIENTE
1. **Pasos 4-7 runtime=False**: los studios Qt6/SDL2/EGL compilan pero los probes no escriben
   /tmp/{qt6,sdl2,egl}-studio-state (cat con dt=20s timeout). Investigar el arranque de las demos.
2. **T-027 / defecto-24**: inestabilidad de QEMU (cuelga de stack) — NO TOCAR (scratchpad).
3. T-015/T-028 intermitente (Running+sin-CPU huérfano) documentado en TICKETS.
4. /bin/dbg, posix_spawn.

## LECCIONES CLAVE (no repetir)
- `rustup default nightly` es OBLIGATORIO (sin default, fixtures del runner fallan masivamente).
- build.py --no-run LIMPIA build/dist: mover eco_work_v12.img a /home/user/ antes.
- dd sobre imagen inexistente = fantasma no arrancable; verificar ls -la + eb 3e 90.
- No usar --solo del headless_runner (cuelga tras T-001 degradado).
- kernel: `CARGO_ENCODED_RUSTFLAGS=$'-C\x1flink-arg=/home/user/portix-os/build/isr.o' cargo +nightly build --release -Z build-std=core,alloc -Z json-target-spec --target x86_64-portix.json` en kernel/; objcopy → dd seek=68 (portix.img Y eco_work_v12.img).
- Límite RAM ~2 GB: cargo -j 2; lecturas QMP en la MISMA sesión; volcados a /tmp, no a $HOME.
- Sonda v22 (`scripts/sonda_ecosistema_gui_linux.py --img build/dist/eco_work_v12.img`):
  watchdog T024-PAUSA para pasadas de silencio; auto-rescate si ninja se atasca.
- Demo y sonda NUNCA a la vez. Log de sonda: /home/user/sonda_ecosistema.log (muere sin SONDA-FIN
  si el sandbox reinicia; el RESUMEN ECOSISTEMA es la fuente de verdad del progreso).
