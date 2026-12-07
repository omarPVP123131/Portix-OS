# RFC-0018 · Escritorios de Linux (Xfce, KDE, GNOME)

- **Estado:** Aprobada
- **Etapa:** producto (después de F)
- **Depende de:** RFC-0015
- **Tickets:** T-006, T-125, T-126, T-127
- **Sustituye / absorbe:** v2.6.0 del ROADMAP; `PLAN_GTK4.md`, `PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`

## Decisión vigente

DRM/KMS completo, evdev, ioctls de VT y `/sys` para udev; seatd, udev mínimo, D-Bus de sistema y
gestor de sesión; orden Xfce (labwc) → KDE Plasma → GNOME (necesita systemd como PID 1). Con
llvmpipe, KDE y GNOME quedan para un perfil «escritorio completo».
