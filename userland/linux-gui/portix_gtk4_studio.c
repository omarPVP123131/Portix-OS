/*
 * portix_gtk4_studio.c — Aplicación gráfica Linux GTK4 + GIO/D-Bus real
 * Compilada dentro de Portix OS (Ring 3) con Debian GCC-14 y pkg-config (gtk4).
 */
#include <gtk/gtk.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    GtkApplication *app;
    GtkWidget *window;
    GtkWidget *status_label;
    GtkWidget *bus_label;
    GtkWidget *progress;
    int events;
    int alt_theme;
    char dbus_name[128];
    char clipboard_text[128];
} StudioState;

static void write_state_file(const StudioState *st, const char *reason) {
    FILE *f = fopen("/tmp/gtk4-studio-state", "w");
    if (!f) {
        return;
    }
    fprintf(f,
            "app=org.portix.Gtk4Studio\n"
            "gtk=%u.%u.%u\n"
            "dbus=%s\n"
            "eventos=%d\n"
            "tema=%d\n"
            "renderer=%s\n" "clipboard=%s\n" "motivo=%s\n",
            gtk_get_major_version(),
            gtk_get_minor_version(),
            gtk_get_micro_version(),
            st->dbus_name[0] ? st->dbus_name : "none",
            st->events,
            st->alt_theme,
            "ver-stdout", st->clipboard_text,
            reason);
    fclose(f);
}

static void refresh_widgets(StudioState *st, const char *reason) {
    char buf[192];
    snprintf(buf, sizeof(buf),
             "Eventos procesados: %d   |   Modo visual: %s",
             st->events,
             st->alt_theme ? "Esmeralda Alto Contraste" : "Zafiro Portix");
    gtk_label_set_text(GTK_LABEL(st->status_label), buf);

    double frac = ((st->events % 5) + 1) / 5.0;
    gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(st->progress), frac);

    if (st->alt_theme) {
        gtk_widget_add_css_class(st->window, "alt-theme");
    } else {
        gtk_widget_remove_css_class(st->window, "alt-theme");
    }
    write_state_file(st, reason);
}

static void on_step_clicked(GtkButton *btn, gpointer user_data) {
    (void)btn;
    StudioState *st = user_data;
    st->events++;
    st->alt_theme = !st->alt_theme;
    refresh_widgets(st, "evento");
    printf("[GTK4-STUDIO] evento=%d tema=%d\n", st->events, st->alt_theme);
    fflush(stdout);
}

static void on_quit_clicked(GtkButton *btn, gpointer user_data) {
    (void)btn;
    StudioState *st = user_data;
    write_state_file(st, "salir_boton");
    printf("[GTK4-STUDIO] salir por boton eventos=%d\n", st->events);
    fflush(stdout);
    g_application_quit(G_APPLICATION(st->app));
}

static void on_clipboard_text(GObject *source, GAsyncResult *res, gpointer user_data) {
    StudioState *st = user_data;
    char *txt = gdk_clipboard_read_text_finish(GDK_CLIPBOARD(source), res, NULL);
    snprintf(st->clipboard_text, sizeof(st->clipboard_text), "%s", txt ? txt : "");
    write_state_file(st, "clipboard_paste");
    printf("[GTK4-STUDIO] clipboard_paste=%s\n", st->clipboard_text);
    fflush(stdout);
    g_free(txt);
}

static gboolean on_key_pressed(GtkEventControllerKey *ctrl,
                               guint keyval,
                               guint keycode,
                               GdkModifierType state,
                               gpointer user_data) {
    (void)ctrl;
    (void)keycode;
    StudioState *st = user_data;
    if (keyval == GDK_KEY_t || keyval == GDK_KEY_T || keyval == GDK_KEY_space || keyval == GDK_KEY_plus) {
        on_step_clicked(NULL, st);
        return TRUE;
    }
    if (keyval == GDK_KEY_c || keyval == GDK_KEY_C) {
        GdkClipboard *clip = gdk_display_get_clipboard(gdk_display_get_default());
        gdk_clipboard_set_text(clip, "PORTIX-GTK4-CLIP-2026");
        snprintf(st->clipboard_text, sizeof(st->clipboard_text), "%s", "PORTIX-GTK4-CLIP-2026");
        write_state_file(st, "clipboard_copy");
        printf("[GTK4-STUDIO] clipboard_copy=PORTIX-GTK4-CLIP-2026\n");
        fflush(stdout);
        return TRUE;
    }
    if (keyval == GDK_KEY_v || keyval == GDK_KEY_V) {
        GdkClipboard *clip = gdk_display_get_clipboard(gdk_display_get_default());
        gdk_clipboard_read_text_async(clip, NULL, on_clipboard_text, st);
        return TRUE;
    }
    if (keyval == GDK_KEY_q || keyval == GDK_KEY_Q ||
        ((state & GDK_CONTROL_MASK) && (keyval == GDK_KEY_q || keyval == GDK_KEY_Q))) {
        write_state_file(st, "salir_tecla");
        printf("[GTK4-STUDIO] salir por tecla eventos=%d\n", st->events);
        fflush(stdout);
        g_application_quit(G_APPLICATION(st->app));
        return TRUE;
    }
    return FALSE;
}

static void install_css(void) {
    static const char *css =
        "window.studio-root {\n"
        "  background-color: #0f172a;\n"
        "  color: #f8fafc;\n"
        "}\n"
        "window.studio-root.alt-theme {\n"
        "  background-color: #064e3b;\n"
        "  color: #ecfdf5;\n"
        "}\n"
        ".studio-banner {\n"
        "  background-color: #1e293b;\n"
        "  padding: 12px 16px;\n"
        "  border-bottom: 2px solid #38bdf8;\n"
        "  font-weight: bold;\n"
        "  font-size: 16px;\n"
        "}\n"
        "window.studio-root.alt-theme .studio-banner {\n"
        "  background-color: #065f46;\n"
        "  border-bottom: 2px solid #34d399;\n"
        "}\n"
        ".studio-card {\n"
        "  background-color: rgba(15, 23, 42, 0.78);\n"
        "  border: 1px solid #38bdf8;\n"
        "  border-radius: 8px;\n"
        "  padding: 14px;\n"
        "}\n"
        "window.studio-root.alt-theme .studio-card {\n"
        "  background-color: rgba(6, 78, 59, 0.88);\n"
        "  border: 1px solid #34d399;\n"
        "}\n";
    GtkCssProvider *provider = gtk_css_provider_new();
    gtk_css_provider_load_from_string(provider, css);
    gtk_style_context_add_provider_for_display(
        gdk_display_get_default(),
        GTK_STYLE_PROVIDER(provider),
        GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(provider);
}

static void on_window_map(GtkWidget *widget, gpointer user_data) {
    (void)user_data;
    GskRenderer *renderer = gtk_native_get_renderer(GTK_NATIVE(widget));
    printf("[GTK4-STUDIO] gsk_renderer=%s\n",
           renderer ? G_OBJECT_TYPE_NAME(renderer) : "none");
    fflush(stdout);
}

static void on_activate(GtkApplication *app, gpointer user_data) {
    StudioState *st = user_data;
    st->app = app;

    GDBusConnection *bus = g_application_get_dbus_connection(G_APPLICATION(app));
    const char *uname = bus ? g_dbus_connection_get_unique_name(bus) : NULL;
    snprintf(st->dbus_name, sizeof(st->dbus_name), "%s", uname ? uname : "none");
    printf("[GTK4-STUDIO] app_id=org.portix.Gtk4Studio gtk=%u.%u.%u dbus_conectado=%d nombre_unico=%s\n",
           gtk_get_major_version(),
           gtk_get_minor_version(),
           gtk_get_micro_version(),
           uname != NULL ? 1 : 0,
           st->dbus_name);
    fflush(stdout);

    install_css();

    st->window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(st->window), "Portix GTK4 Studio (GCC-14 + GTK4)");
    gtk_window_set_default_size(GTK_WINDOW(st->window), 500, 320);
    gtk_widget_add_css_class(st->window, "studio-root");

    GtkWidget *outer = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_window_set_child(GTK_WINDOW(st->window), outer);

    GtkWidget *banner = gtk_label_new("PORTIX OS  •  ESTUDIO GRAFICO GTK4 COMPILADO EN RING 3");
    gtk_widget_add_css_class(banner, "studio-banner");
    gtk_label_set_xalign(GTK_LABEL(banner), 0.0f);
    gtk_box_append(GTK_BOX(outer), banner);

    GtkWidget *card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_start(card, 16);
    gtk_widget_set_margin_end(card, 16);
    gtk_widget_add_css_class(card, "studio-card");
    gtk_box_append(GTK_BOX(outer), card);

    char bus_info[256];
    snprintf(bus_info, sizeof(bus_info),
             "GTK %u.%u.%u  |  GSK Cairo  |  Wayland wl_shm  |  D-Bus: %s",
             gtk_get_major_version(),
             gtk_get_minor_version(),
             gtk_get_micro_version(),
             st->dbus_name);
    st->bus_label = gtk_label_new(bus_info);
    gtk_label_set_xalign(GTK_LABEL(st->bus_label), 0.0f);
    gtk_box_append(GTK_BOX(card), st->bus_label);

    st->status_label = gtk_label_new("");
    gtk_label_set_xalign(GTK_LABEL(st->status_label), 0.0f);
    gtk_box_append(GTK_BOX(card), st->status_label);

    st->progress = gtk_progress_bar_new();
    gtk_progress_bar_set_show_text(GTK_PROGRESS_BAR(st->progress), TRUE);
    gtk_box_append(GTK_BOX(card), st->progress);

    GtkWidget *btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    gtk_widget_set_margin_start(btn_row, 16);
    gtk_widget_set_margin_end(btn_row, 16);
    gtk_widget_set_margin_bottom(btn_row, 14);
    gtk_box_append(GTK_BOX(outer), btn_row);

    GtkWidget *btn_step = gtk_button_new_with_label("+1 Evento / Tema (T)");
    gtk_widget_set_hexpand(btn_step, TRUE);
    g_signal_connect(btn_step, "clicked", G_CALLBACK(on_step_clicked), st);
    gtk_box_append(GTK_BOX(btn_row), btn_step);

    GtkWidget *btn_quit = gtk_button_new_with_label("Salir Limpio (Q)");
    gtk_widget_set_hexpand(btn_quit, TRUE);
    g_signal_connect(btn_quit, "clicked", G_CALLBACK(on_quit_clicked), st);
    gtk_box_append(GTK_BOX(btn_row), btn_quit);

    GtkEventController *key_ctrl = gtk_event_controller_key_new();
    g_signal_connect(key_ctrl, "key-pressed", G_CALLBACK(on_key_pressed), st);
    gtk_widget_add_controller(st->window, key_ctrl);

    g_signal_connect(st->window, "map", G_CALLBACK(on_window_map), st);
    refresh_widgets(st, "inicio");
    gtk_window_present(GTK_WINDOW(st->window));
}

int main(int argc, char **argv) {
    StudioState st;
    memset(&st, 0, sizeof(st));

    GtkApplication *app = gtk_application_new("org.portix.Gtk4Studio", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(on_activate), &st);
    int rc = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return rc;
}
