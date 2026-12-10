// kernel/src/drivers/gpu/mod.rs — Dispositivo DRM/KMS de Portix (/dev/dri/card0).
// [T-151] Solo `drm_device`: un CRTC, un conector y dumb buffers XRGB8888 sobre el
// framebuffer del firmware, sin aceleración ni memoria de vídeo propia. Las
// pruebas que cuentan las pide T-185; hoy solo lo ejercita la sonda gráfica.

pub mod drm_device;
