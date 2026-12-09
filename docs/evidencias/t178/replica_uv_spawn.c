/* t_uvreal.c — uv_spawn real (libuv 1.50) como lo usa cmWorkerPool de CMake:
 * un hilo trabajador con su propio bucle uv lanza el proceso con stdin
 * ignorado, stdout/stderr por tubería y cwd. Imprime err, nombre y texto.
 * Uso: ./t_uvreal programa cwd [args...]
 */
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <uv.h>

static char **g_args;
static const char *g_cwd;
static uv_pipe_t p_out, p_err;
static uv_process_t proc;
static unsigned char *capt; static size_t capt_n, capt_cap;
extern char **environ;

/* Contenido determinista, como la salida de «g++ -dM -E»: líneas #define. */
static size_t genera(unsigned char *dst, size_t n) {
    size_t k = 0; unsigned i = 0; char l[64];
    while (k < n) {
        int m = snprintf(l, sizeof l, "#define __PORTIX_MACRO_%u__ %u\n", i, i * 7u);
        for (int j = 0; j < m && k < n; j++) { if (dst) dst[k] = (unsigned char)l[j]; k++; }
        i++;
    }
    return k;
}

static void alloc_cb(uv_handle_t *h, size_t s, uv_buf_t *b) { (void)h; b->base = malloc(s); b->len = s; }
static void read_cb(uv_stream_t *s, ssize_t n, const uv_buf_t *b) {
    if (n > 0 && s == (uv_stream_t *)&p_out) {
        if (capt_n + (size_t)n > capt_cap) { capt_cap = (capt_n + n) * 2; capt = realloc(capt, capt_cap); }
        memcpy(capt + capt_n, b->base, n); capt_n += n;
    }
    if (n > 0 && s != (uv_stream_t *)&p_out) printf("T-UVREAL salida(err): %.*s\n", (int)(n > 200 ? 200 : n), b->base);
    if (n < 0) uv_close((uv_handle_t *)s, NULL);
    free(b->base);
}
static void exit_cb(uv_process_t *p, int64_t st, int sig) {
    printf("T-UVREAL exit estado=%lld senal=%d\n", (long long)st, sig);
    uv_close((uv_handle_t *)p, NULL);
}

static int lanzar(const char *donde) {
    uv_loop_t loop;
    uv_loop_init(&loop);
    uv_pipe_init(&loop, &p_out, 0);
    uv_pipe_init(&loop, &p_err, 0);
    uv_stdio_container_t io[3];
    io[0].flags = UV_IGNORE;
    io[1].flags = UV_CREATE_PIPE | UV_WRITABLE_PIPE; io[1].data.stream = (uv_stream_t *)&p_out;
    io[2].flags = UV_CREATE_PIPE | UV_WRITABLE_PIPE; io[2].data.stream = (uv_stream_t *)&p_err;
    uv_process_options_t o;
    memset(&o, 0, sizeof o);
    o.exit_cb = exit_cb;
    o.file = g_args[0];
    o.args = g_args;
    o.cwd = g_cwd;
    o.flags = UV_PROCESS_WINDOWS_HIDE;
    o.stdio_count = 3;
    o.stdio = io;
    int e = uv_spawn(&loop, &proc, &o);
    const char *txt = uv_strerror(e);
    printf("T-UVREAL %s spawn err=%d nombre=%s texto='%s' len=%zu\n", donde, e,
           e ? uv_err_name(e) : "-", txt ? txt : "(null)", txt ? strlen(txt) : 0);
    if (e == 0) {
        uv_read_start((uv_stream_t *)&p_out, alloc_cb, read_cb);
        uv_read_start((uv_stream_t *)&p_err, alloc_cb, read_cb);
    } else {
        uv_close((uv_handle_t *)&p_out, NULL);
        uv_close((uv_handle_t *)&p_err, NULL);
        uv_close((uv_handle_t *)&proc, NULL);
    }
    capt_n = 0;
    uv_run(&loop, UV_RUN_DEFAULT);
    uv_loop_close(&loop);
    int mal = 0;
    if (e == 0 && g_args[1] && strcmp(g_args[1], "--genera") == 0) {
        size_t n = strtoul(g_args[2], NULL, 10);
        unsigned char *esp = malloc(n + 1);
        genera(esp, n);
        size_t dif = (size_t)-1;
        for (size_t i = 0; i < n && i < capt_n; i++) if (esp[i] != capt[i]) { dif = i; break; }
        mal = capt_n != n || dif != (size_t)-1;
        printf("T-UVREAL %s captura=%zu esperado=%zu primer_byte_distinto=%ld %s\n", donde, capt_n, n,
               dif == (size_t)-1 ? -1L : (long)dif, mal ? "CAPTURA-MAL" : "CAPTURA-OK");
        free(esp);
    } else if (e == 0 && capt_n) {
        printf("T-UVREAL salida(out): %.*s\n", (int)(capt_n > 200 ? 200 : capt_n), capt);
    }
    return e != 0 || mal;
}

static void *hilo(void *a) { (void)a; return (void *)(long)lanzar("hilo"); }

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "--nada") == 0) { puts("T-UVREAL hijo vivo"); return 0; }
    if (argc > 2 && strcmp(argv[1], "--genera") == 0) {
        /* Como cc1plus: escrituras de 8192 bytes por stdout. */
        size_t n = strtoul(argv[2], NULL, 10);
        unsigned char *b = malloc(n + 1);
        genera(b, n);
        for (size_t k = 0; k < n; ) {
            size_t c = n - k > 8192 ? 8192 : n - k;
            ssize_t w = write(1, b + k, c);
            if (w <= 0) return 3;
            k += (size_t)w;
        }
        return 0;
    }
    if (argc > 2 && strcmp(argv[1], "--ninja") == 0) {
        /* Como ninja 1.12: /bin/sh -c ORDEN en su propio grupo, stdin de
         * /dev/null, stdout y stderr a una tubería, máscara y señales por
         * defecto restauradas, POSIX_SPAWN_USEVFORK. */
        int tub[2];
        if (pipe(tub)) return 4;
        fcntl(tub[0], F_SETFD, FD_CLOEXEC);
        posix_spawn_file_actions_t a; posix_spawnattr_t at;
        posix_spawn_file_actions_init(&a); posix_spawnattr_init(&at);
        posix_spawn_file_actions_addclose(&a, tub[0]);
        posix_spawn_file_actions_addopen(&a, 0, "/dev/null", O_RDONLY, 0);
        posix_spawn_file_actions_adddup2(&a, tub[1], 1);
        posix_spawn_file_actions_adddup2(&a, tub[1], 2);
        posix_spawn_file_actions_addclose(&a, tub[1]);
        sigset_t m; sigemptyset(&m);
        posix_spawnattr_setsigmask(&at, &m);
        sigset_t d; sigemptyset(&d); sigaddset(&d, SIGINT); sigaddset(&d, SIGTERM); sigaddset(&d, SIGHUP);
        posix_spawnattr_setsigdefault(&at, &d);
        posix_spawnattr_setflags(&at, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGMASK | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_USEVFORK);
        char *sa[] = { "/bin/sh", "-c", argv[2], NULL };
        pid_t pid;
        int r = posix_spawn(&pid, "/bin/sh", &a, &at, sa, environ);
        close(tub[1]);
        if (r) { printf("T-UVREAL-NINJA posix_spawn=%d\n", r); return 5; }
        char buf[4096]; ssize_t n;
        while ((n = read(tub[0], buf, sizeof buf)) > 0) (void)!write(1, buf, n);
        int st = 0; waitpid(pid, &st, 0);
        printf("T-UVREAL-NINJA estado=%d\n", st);
        return 0;
    }
    if (argc < 3) { fprintf(stderr, "uso: t_uvreal programa cwd [args]\n"); return 2; }
    setvbuf(stdout, NULL, _IONBF, 0);
    g_cwd = argv[2];
    char **a = calloc(argc, sizeof *a);
    a[0] = argv[1];
    for (int i = 3; i < argc; i++) a[i - 2] = argv[i];
    g_args = a;
    int f = lanzar("principal");
    pthread_t t; void *r = NULL;
    pthread_create(&t, NULL, hilo, NULL);
    pthread_join(t, &r);
    f += (int)(long)r;
    printf("T-UVREAL-FIN fallos=%d %s\n", f, f ? "HAY-FALLO" : "TODO-OK");
    return f != 0;
}
