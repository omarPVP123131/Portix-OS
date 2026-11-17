/*
 * portix_egl_studio.c — EGL + OpenGL ES 2 (Mesa llvmpipe) sobre Wayland en Portix.
 * Abre /dev/dri/card0, crea contexto GLES2 vía EGL y anima un triángulo.
 */
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>

static void write_state(int frames, const char *reason) {
    FILE *f = fopen("/tmp/egl-studio-state", "w");
    if (!f) return;
    fprintf(f, "app=org.portix.EglStudio\nframes=%d\nmotivo=%s\n", frames, reason);
    fclose(f);
}

int main(void) {
    int dri = open("/dev/dri/card0", O_RDWR);
    printf("[EGL-STUDIO] dri=%s\n", dri >= 0 ? "card0" : "sin-card0");
    fflush(stdout);

    struct wl_display *dpy = wl_display_connect(NULL);
    if (!dpy) { printf("[EGL-STUDIO] wayland fallo\n"); return 1; }
    EGLDisplay edpy = eglGetDisplay((EGLNativeDisplayType)dpy);
    if (edpy == EGL_NO_DISPLAY || !eglInitialize(edpy, NULL, NULL)) {
        printf("[EGL-STUDIO] eglInitialize fallo\n");
        return 1;
    }
    printf("[EGL-STUDIO] egl=%s vendor=%s\n", eglQueryString(edpy, EGL_VERSION),
           eglQueryString(edpy, EGL_VENDOR));
    fflush(stdout);

    EGLint cfg_attrs[] = { EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RENDERABLE_TYPE,
                           EGL_OPENGL_ES2_BIT, EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8,
                           EGL_BLUE_SIZE, 8, EGL_NONE };
    EGLConfig cfg;
    EGLint ncfg = 0;
    eglChooseConfig(edpy, cfg_attrs, &cfg, 1, &ncfg);
    EGLint ctx_attrs[] = { EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE };
    EGLContext ctx = eglCreateContext(edpy, ncfg ? cfg : NULL, EGL_NO_CONTEXT, ctx_attrs);
    if (ctx == EGL_NO_CONTEXT) { printf("[EGL-STUDIO] contexto fallo\n"); return 1; }
    eglMakeCurrent(edpy, EGL_NO_SURFACE, EGL_NO_SURFACE, ctx);
    printf("[EGL-STUDIO] renderer=%s\n", (const char *)glGetString(GL_RENDERER));
    printf("[EGL-STUDIO] version=%s\n", (const char *)glGetString(GL_VERSION));
    fflush(stdout);

    int frames = 0;
    write_state(frames, "inicio");
    for (int i = 0; i < 120; i++) {
        float t = (i % 60) / 60.0f;
        glViewport(0, 0, 320, 240);
        glClearColor(0.06f + t * 0.2f, 0.09f, 0.16f, 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        frames++;
        if (i == 30) {
            printf("[EGL-STUDIO] evento=1 frames=%d\n", frames);
            fflush(stdout);
            write_state(frames, "evento");
        }
        usleep(16000);
    }
    write_state(frames, "salir");
    printf("[EGL-STUDIO] salir frames=%d\n", frames);
    fflush(stdout);
    eglDestroyContext(edpy, ctx);
    eglTerminate(edpy);
    wl_display_disconnect(dpy);
    if (dri >= 0) close(dri);
    return 0;
}
