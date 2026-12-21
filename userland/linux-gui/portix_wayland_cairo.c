/*
 * portix_wayland_cairo.c — Aplicación gráfica Linux nativa Wayland + Cairo
 * Compilada dentro de Portix OS (Ring 3) con Debian GCC-14, pkgconf y wayland-scanner.
 */
#define _GNU_SOURCE
#include <cairo/cairo.h>
#include <errno.h>
#include <linux/input-event-codes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>

#include "xdg-shell-client-protocol.h"

#define WIN_W 480
#define WIN_H 320

struct ShmSlot {
    struct wl_buffer *buffer;
    size_t offset;
    bool busy;
};

struct App {
    struct wl_display *display;
    struct wl_registry *registry;
    struct wl_compositor *compositor;
    struct wl_shm *shm;
    struct wl_seat *seat;
    struct wl_keyboard *keyboard;
    struct wl_pointer *pointer;
    struct wl_output *output;
    struct xdg_wm_base *wm_base;
    struct wl_surface *surface;
    struct xdg_surface *xdg_surface;
    struct xdg_toplevel *toplevel;

    int pool_fd;
    uint8_t *pool_mem;
    size_t pool_bytes;
    struct wl_shm_pool *pool;
    struct ShmSlot slots[2];

    char out_make[64];
    char out_model[64];
    int out_w;
    int out_h;
    int out_refresh;
    int out_scale;
    int out_done;

    int pointer_x;
    int pointer_y;
    int palette;
    int key_events;
    int click_events;
    int frames_drawn;
    bool configured;
    bool running;
};

static void persist_state(const struct App *app, const char *reason) {
    FILE *f = fopen("/tmp/wl-studio-state", "w");
    if (!f) {
        return;
    }
    fprintf(f,
            "app=org.portix.WaylandStudio\n"
            "output=%s/%s:%dx%d@%d:scale=%d:done=%d\n"
            "teclas=%d\n"
            "clics=%d\n"
            "paleta=%d\n"
            "frames=%d\n"
            "motivo=%s\n",
            app->out_make[0] ? app->out_make : "?",
            app->out_model[0] ? app->out_model : "?",
            app->out_w, app->out_h, app->out_refresh,
            app->out_scale, app->out_done,
            app->key_events, app->click_events,
            app->palette, app->frames_drawn, reason);
    fclose(f);
}

static void buffer_release(void *data, struct wl_buffer *wl_buffer) {
    struct App *app = data;
    for (int i = 0; i < 2; i++) {
        if (app->slots[i].buffer == wl_buffer) {
            app->slots[i].busy = false;
        }
    }
}

static const struct wl_buffer_listener buffer_listener = {
    .release = buffer_release,
};

static bool init_shm_buffers(struct App *app) {
    const size_t stride = WIN_W * 4;
    const size_t single_size = stride * WIN_H;
    const size_t double_size = single_size * 2;

    app->pool_fd = memfd_create("portix-wl-studio", MFD_CLOEXEC);
    if (app->pool_fd < 0) {
        perror("memfd_create");
        return false;
    }
    if (ftruncate(app->pool_fd, (off_t)single_size) < 0) {
        perror("ftruncate inicial");
        return false;
    }
    app->pool = wl_shm_create_pool(app->shm, app->pool_fd, (int32_t)single_size);
    if (!app->pool) {
        return false;
    }

    /* Ejercita wl_shm_pool_resize real en el compositor de Portix OS */
    if (ftruncate(app->pool_fd, (off_t)double_size) < 0) {
        perror("ftruncate doble");
        return false;
    }
    wl_shm_pool_resize(app->pool, (int32_t)double_size);
    app->pool_mem = mmap(NULL, double_size, PROT_READ | PROT_WRITE, MAP_SHARED, app->pool_fd, 0);
    if (app->pool_mem == MAP_FAILED) {
        perror("mmap");
        app->pool_mem = NULL;
        return false;
    }
    app->pool_bytes = double_size;

    for (int i = 0; i < 2; i++) {
        app->slots[i].offset = (size_t)i * single_size;
        app->slots[i].busy = false;
        app->slots[i].buffer = wl_shm_pool_create_buffer(
            app->pool,
            (int32_t)app->slots[i].offset,
            WIN_W,
            WIN_H,
            (int32_t)stride,
            WL_SHM_FORMAT_ARGB8888);
        wl_buffer_add_listener(app->slots[i].buffer, &buffer_listener, app);
    }
    printf("[WL-STUDIO] shm_pool_resize=%zu ok\n", double_size);
    fflush(stdout);
    return true;
}

static void draw_rounded_box(cairo_t *cr, double x, double y, double w, double h) {
    cairo_rectangle(cr, x, y, w, h);
}

static void render_frame(struct App *app) {
    if (!app->configured) {
        return;
    }
    if (!app->pool && !init_shm_buffers(app)) {
        app->running = false;
        return;
    }
    int idx = !app->slots[0].busy ? 0 : (!app->slots[1].busy ? 1 : 0);
    uint8_t *dst = app->pool_mem + app->slots[idx].offset;

    static const double bg_palettes[4][3] = {
        {0.07, 0.11, 0.20},
        {0.12, 0.22, 0.16},
        {0.24, 0.11, 0.22},
        {0.23, 0.16, 0.07},
    };
    static const double accent_palettes[4][3] = {
        {0.22, 0.74, 0.97},
        {0.20, 0.85, 0.55},
        {0.95, 0.45, 0.72},
        {0.98, 0.74, 0.22},
    };
    const int p = app->palette & 3;

    cairo_surface_t *surf = cairo_image_surface_create_for_data(
        dst, CAIRO_FORMAT_ARGB32, WIN_W, WIN_H, WIN_W * 4);
    cairo_t *cr = cairo_create(surf);

    /* Fondo principal */
    cairo_set_source_rgb(cr, bg_palettes[p][0], bg_palettes[p][1], bg_palettes[p][2]);
    cairo_paint(cr);

    /* Cabecera superior */
    cairo_set_source_rgb(cr, accent_palettes[p][0] * 0.30,
                         accent_palettes[p][1] * 0.30,
                         accent_palettes[p][2] * 0.35);
    draw_rounded_box(cr, 0, 0, WIN_W, 54);
    cairo_fill(cr);

    cairo_set_source_rgb(cr, accent_palettes[p][0], accent_palettes[p][1], accent_palettes[p][2]);
    cairo_rectangle(cr, 0, 52, WIN_W, 3);
    cairo_fill(cr);

    cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 17.0);
    cairo_set_source_rgb(cr, 0.97, 0.98, 1.0);
    cairo_move_to(cr, 20, 33);
    cairo_show_text(cr, "PORTIX WAYLAND STUDIO  |  GCC-14 + CAIRO");

    /* Tarjeta de telemetría Wayland */
    cairo_set_source_rgba(cr, 0.04, 0.06, 0.11, 0.82);
    draw_rounded_box(cr, 20, 72, WIN_W - 40, 152);
    cairo_fill(cr);
    cairo_set_line_width(cr, 2.0);
    cairo_set_source_rgb(cr, accent_palettes[p][0], accent_palettes[p][1], accent_palettes[p][2]);
    draw_rounded_box(cr, 20, 72, WIN_W - 40, 152);
    cairo_stroke(cr);

    char line1[256];
    char line2[256];
    char line3[256];
    snprintf(line1, sizeof(line1), "Salida wl_output: %s %s (%dx%d @ %d Hz, escala %d)",
             app->out_make[0] ? app->out_make : "Portix",
             app->out_model[0] ? app->out_model : "LFB",
             app->out_w, app->out_h, app->out_refresh / 1000, app->out_scale);
    snprintf(line2, sizeof(line2), "Eventos recibidos -> Teclas: %d   Clics: %d   Paleta: #%d",
             app->key_events, app->click_events, p + 1);
    snprintf(line3, sizeof(line3), "Buffer ARGB8888 memfd + wl_shm_pool.resize (%zu KiB) | Frame #%d",
             app->pool_bytes / 1024, app->frames_drawn + 1);

    cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
    cairo_set_font_size(cr, 13.5);
    cairo_set_source_rgb(cr, 0.86, 0.92, 0.99);
    cairo_move_to(cr, 34, 104);
    cairo_show_text(cr, line1);
    cairo_move_to(cr, 34, 134);
    cairo_show_text(cr, line2);
    cairo_move_to(cr, 34, 164);
    cairo_show_text(cr, line3);

    /* Barra visual reactiva a las entradas */
    double progress = ((app->key_events + app->click_events) % 6 + 1) / 6.0;
    cairo_set_source_rgb(cr, 0.16, 0.20, 0.28);
    cairo_rectangle(cr, 34, 184, WIN_W - 68, 22);
    cairo_fill(cr);
    cairo_set_source_rgb(cr, accent_palettes[p][0], accent_palettes[p][1], accent_palettes[p][2]);
    cairo_rectangle(cr, 34, 184, (WIN_W - 68) * progress, 22);
    cairo_fill(cr);

    /* Botón 1: cambiar paleta (x=24..224, y=248..292) */
    cairo_set_source_rgb(cr, accent_palettes[p][0], accent_palettes[p][1], accent_palettes[p][2]);
    draw_rounded_box(cr, 24, 248, 200, 44);
    cairo_fill(cr);
    cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    cairo_set_font_size(cr, 14.0);
    cairo_set_source_rgb(cr, 0.05, 0.08, 0.14);
    cairo_move_to(cr, 44, 275);
    cairo_show_text(cr, "+ Paleta / Tema (T)");

    /* Botón 2: cerrar limpio (x=256..456, y=248..292) */
    cairo_set_source_rgb(cr, 0.88, 0.26, 0.30);
    draw_rounded_box(cr, 256, 248, 200, 44);
    cairo_fill(cr);
    cairo_set_source_rgb(cr, 1.0, 1.0, 1.0);
    cairo_move_to(cr, 304, 275);
    cairo_show_text(cr, "Salir Limpio (Q)");

    cairo_destroy(cr);
    cairo_surface_flush(surf);
    cairo_surface_destroy(surf);

    app->slots[idx].busy = true;
    app->frames_drawn++;
    wl_surface_attach(app->surface, app->slots[idx].buffer, 0, 0);
    wl_surface_damage(app->surface, 0, 0, WIN_W, WIN_H);
    wl_surface_commit(app->surface);
    wl_display_flush(app->display);
    persist_state(app, "render");
}

/* ── Listeners xdg-shell ─────────────────────────────────────────────────── */
static void wm_base_ping(void *data, struct xdg_wm_base *wm, uint32_t serial) {
    (void)data;
    xdg_wm_base_pong(wm, serial);
}
static const struct xdg_wm_base_listener wm_base_listener = {.ping = wm_base_ping};

static void xdg_surface_configure(void *data, struct xdg_surface *xs, uint32_t serial) {
    struct App *app = data;
    xdg_surface_ack_configure(xs, serial);
    app->configured = true;
    render_frame(app);
}
static const struct xdg_surface_listener xdg_surface_listener = {
    .configure = xdg_surface_configure,
};

static void toplevel_configure(void *data, struct xdg_toplevel *top,
                               int32_t w, int32_t h, struct wl_array *states) {
    (void)data;
    (void)top;
    (void)w;
    (void)h;
    (void)states;
}
static void toplevel_close(void *data, struct xdg_toplevel *top) {
    (void)top;
    struct App *app = data;
    app->running = false;
}
static const struct xdg_toplevel_listener toplevel_listener = {
    .configure = toplevel_configure,
    .close = toplevel_close,
};

/* ── Listeners wl_output ─────────────────────────────────────────────────── */
static void out_geometry(void *data, struct wl_output *o, int32_t x, int32_t y,
                         int32_t pw, int32_t ph, int32_t subp,
                         const char *make, const char *model, int32_t tr) {
    (void)o; (void)x; (void)y; (void)pw; (void)ph; (void)subp; (void)tr;
    struct App *app = data;
    snprintf(app->out_make, sizeof(app->out_make), "%s", make ? make : "");
    snprintf(app->out_model, sizeof(app->out_model), "%s", model ? model : "");
}
static void out_mode(void *data, struct wl_output *o, uint32_t flags,
                     int32_t w, int32_t h, int32_t refresh) {
    (void)o; (void)flags;
    struct App *app = data;
    app->out_w = w;
    app->out_h = h;
    app->out_refresh = refresh;
}
static void out_done_ev(void *data, struct wl_output *o) {
    (void)o;
    struct App *app = data;
    app->out_done = 1;
    printf("[WL-STUDIO] output=%s/%s mode=%dx%d@%d scale=%d done=1\n",
           app->out_make, app->out_model, app->out_w, app->out_h,
           app->out_refresh, app->out_scale);
    fflush(stdout);
}
static void out_scale_ev(void *data, struct wl_output *o, int32_t factor) {
    (void)o;
    struct App *app = data;
    app->out_scale = factor;
}
static const struct wl_output_listener output_listener = {
    .geometry = out_geometry,
    .mode = out_mode,
    .done = out_done_ev,
    .scale = out_scale_ev,
};

/* ── Listeners wl_keyboard y wl_pointer ──────────────────────────────────── */
static void kb_keymap(void *data, struct wl_keyboard *kb, uint32_t fmt, int fd, uint32_t sz) {
    (void)data; (void)kb; (void)fmt; (void)sz;
    if (fd >= 0) {
        close(fd);
    }
}
static void kb_enter(void *data, struct wl_keyboard *kb, uint32_t serial,
                     struct wl_surface *s, struct wl_array *keys) {
    (void)data; (void)kb; (void)serial; (void)s; (void)keys;
}
static void kb_leave(void *data, struct wl_keyboard *kb, uint32_t serial, struct wl_surface *s) {
    (void)data; (void)kb; (void)serial; (void)s;
}
static void kb_key(void *data, struct wl_keyboard *kb, uint32_t serial,
                   uint32_t time, uint32_t key, uint32_t state) {
    (void)kb; (void)serial; (void)time;
    struct App *app = data;
    if (state != WL_KEYBOARD_KEY_STATE_PRESSED) {
        return;
    }
    if (key == KEY_T || key == KEY_SPACE) {
        app->key_events++;
        app->palette = (app->palette + 1) % 4;
        printf("[WL-STUDIO] key=tema teclas=%d paleta=%d\n", app->key_events, app->palette);
        fflush(stdout);
        render_frame(app);
    } else if (key == KEY_Q || key == KEY_ESC) {
        app->key_events++;
        persist_state(app, "salir_tecla");
        printf("[WL-STUDIO] key=salir teclas=%d\n", app->key_events);
        fflush(stdout);
        app->running = false;
    }
}
static void kb_modifiers(void *data, struct wl_keyboard *kb, uint32_t serial,
                         uint32_t dep, uint32_t lat, uint32_t lock, uint32_t grp) {
    (void)data; (void)kb; (void)serial; (void)dep; (void)lat; (void)lock; (void)grp;
}
static const struct wl_keyboard_listener keyboard_listener = {
    .keymap = kb_keymap,
    .enter = kb_enter,
    .leave = kb_leave,
    .key = kb_key,
    .modifiers = kb_modifiers,
};

static void ptr_enter(void *data, struct wl_pointer *p, uint32_t serial,
                      struct wl_surface *s, wl_fixed_t sx, wl_fixed_t sy) {
    (void)p; (void)serial; (void)s;
    struct App *app = data;
    app->pointer_x = wl_fixed_to_int(sx);
    app->pointer_y = wl_fixed_to_int(sy);
}
static void ptr_leave(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s) {
    (void)data; (void)p; (void)serial; (void)s;
}
static void ptr_motion(void *data, struct wl_pointer *p, uint32_t time,
                       wl_fixed_t sx, wl_fixed_t sy) {
    (void)p; (void)time;
    struct App *app = data;
    app->pointer_x = wl_fixed_to_int(sx);
    app->pointer_y = wl_fixed_to_int(sy);
}
static void ptr_button(void *data, struct wl_pointer *p, uint32_t serial,
                       uint32_t time, uint32_t button, uint32_t state) {
    (void)p; (void)serial; (void)time;
    struct App *app = data;
    if (button != BTN_LEFT || state != WL_POINTER_BUTTON_STATE_PRESSED) {
        return;
    }
    int x = app->pointer_x;
    int y = app->pointer_y;
    if (x >= 24 && x < 224 && y >= 248 && y < 292) {
        app->click_events++;
        app->palette = (app->palette + 1) % 4;
        printf("[WL-STUDIO] click=tema clics=%d paleta=%d x=%d y=%d\n",
               app->click_events, app->palette, x, y);
        fflush(stdout);
        render_frame(app);
    } else if (x >= 256 && x < 456 && y >= 248 && y < 292) {
        app->click_events++;
        persist_state(app, "salir_clic");
        printf("[WL-STUDIO] click=salir clics=%d x=%d y=%d\n",
               app->click_events, x, y);
        fflush(stdout);
        app->running = false;
    }
}
static void ptr_axis(void *data, struct wl_pointer *p, uint32_t t, uint32_t ax, wl_fixed_t v) {
    (void)data; (void)p; (void)t; (void)ax; (void)v;
}
static const struct wl_pointer_listener pointer_listener = {
    .enter = ptr_enter,
    .leave = ptr_leave,
    .motion = ptr_motion,
    .button = ptr_button,
    .axis = ptr_axis,
};

static void seat_capabilities(void *data, struct wl_seat *seat, uint32_t caps) {
    struct App *app = data;
    if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) && !app->keyboard) {
        app->keyboard = wl_seat_get_keyboard(seat);
        wl_keyboard_add_listener(app->keyboard, &keyboard_listener, app);
    }
    if ((caps & WL_SEAT_CAPABILITY_POINTER) && !app->pointer) {
        app->pointer = wl_seat_get_pointer(seat);
        wl_pointer_add_listener(app->pointer, &pointer_listener, app);
    }
}
static const struct wl_seat_listener seat_listener = {
    .capabilities = seat_capabilities,
};

static void registry_global(void *data, struct wl_registry *reg,
                            uint32_t name, const char *iface, uint32_t version) {
    struct App *app = data;
    if (strcmp(iface, wl_compositor_interface.name) == 0) {
        app->compositor = wl_registry_bind(reg, name, &wl_compositor_interface,
                                           version < 4 ? version : 4);
    } else if (strcmp(iface, wl_shm_interface.name) == 0) {
        app->shm = wl_registry_bind(reg, name, &wl_shm_interface, 1);
    } else if (strcmp(iface, wl_seat_interface.name) == 0) {
        app->seat = wl_registry_bind(reg, name, &wl_seat_interface, 1);
        wl_seat_add_listener(app->seat, &seat_listener, app);
    } else if (strcmp(iface, wl_output_interface.name) == 0) {
        uint32_t v = version < 3 ? version : 3;
        app->output = wl_registry_bind(reg, name, &wl_output_interface, v);
        wl_output_add_listener(app->output, &output_listener, app);
    } else if (strcmp(iface, xdg_wm_base_interface.name) == 0) {
        uint32_t v = version < 2 ? version : 2;
        app->wm_base = wl_registry_bind(reg, name, &xdg_wm_base_interface, v);
        xdg_wm_base_add_listener(app->wm_base, &wm_base_listener, app);
    }
}
static void registry_remove(void *data, struct wl_registry *reg, uint32_t name) {
    (void)data; (void)reg; (void)name;
}
static const struct wl_registry_listener registry_listener = {
    .global = registry_global,
    .global_remove = registry_remove,
};

int main(void) {
    struct App app;
    memset(&app, 0, sizeof(app));
    app.pool_fd = -1;
    app.out_scale = 1;
    app.running = true;

    app.display = wl_display_connect(NULL);
    if (!app.display) {
        fprintf(stderr, "[WL-STUDIO-FAIL] no se pudo conectar a WAYLAND_DISPLAY\n");
        return 1;
    }
    app.registry = wl_display_get_registry(app.display);
    wl_registry_add_listener(app.registry, &registry_listener, &app);
    wl_display_roundtrip(app.display);
    wl_display_roundtrip(app.display);

    if (!app.compositor || !app.shm || !app.wm_base) {
        fprintf(stderr, "[WL-STUDIO-FAIL] faltan globales Wayland esenciales\n");
        return 1;
    }

    app.surface = wl_compositor_create_surface(app.compositor);
    app.xdg_surface = xdg_wm_base_get_xdg_surface(app.wm_base, app.surface);
    xdg_surface_add_listener(app.xdg_surface, &xdg_surface_listener, &app);
    app.toplevel = xdg_surface_get_toplevel(app.xdg_surface);
    xdg_toplevel_add_listener(app.toplevel, &toplevel_listener, &app);
    xdg_toplevel_set_title(app.toplevel, "Portix Wayland Studio (GCC-14 + Cairo)");
    xdg_toplevel_set_app_id(app.toplevel, "org.portix.WaylandStudio");
    wl_surface_commit(app.surface);

    while (app.running && wl_display_dispatch(app.display) != -1) {
    }

    for (int i = 0; i < 2; i++) {
        if (app.slots[i].buffer) {
            wl_buffer_destroy(app.slots[i].buffer);
        }
    }
    if (app.pool) {
        wl_shm_pool_destroy(app.pool);
    }
    if (app.pool_mem) {
        munmap(app.pool_mem, app.pool_bytes);
    }
    if (app.pool_fd >= 0) {
        close(app.pool_fd);
    }
    if (app.output && wl_output_get_version(app.output) >= WL_OUTPUT_RELEASE_SINCE_VERSION) {
        wl_output_release(app.output);
    }
    if (app.toplevel) {
        xdg_toplevel_destroy(app.toplevel);
    }
    if (app.xdg_surface) {
        xdg_surface_destroy(app.xdg_surface);
    }
    if (app.surface) {
        wl_surface_destroy(app.surface);
    }
    wl_display_flush(app.display);
    wl_display_disconnect(app.display);
    printf("[WL-STUDIO] salida limpia frames=%d teclas=%d clics=%d\n",
           app.frames_drawn, app.key_events, app.click_events);
    fflush(stdout);
    return 0;
}
