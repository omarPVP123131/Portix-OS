/* p_tuberia3.c — riguroso de tuberías (Hito 2, Fase C, pendiente 1).
 *
 * Cubre, sin depender de CMake ni Qt: capacidad y EAGAIN en escritura no
 * bloqueante, integridad de contenido con escrituras parciales, EPIPE+SIGPIPE
 * (manejador, bloqueada, ignorada), descripción de fichero abierta compartida
 * entre dup() y fork() (O_NONBLOCK), y FD_CLOEXEC (dup lo limpia, fork lo
 * conserva, exec lo cierra).
 *
 * Debe dar PASS completo en Linux y en Portix. Sale con 1 si algo falla.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static volatile sig_atomic_t g_sigpipe;
static int fallos = 0;
static const char *ruta_self = "/root/p_tuberia3";

static void manejador(int s) { (void)s; g_sigpipe++; }

static void ok(const char *t, const char *detalle) {
    printf("[%s] PASS %s\n", t, detalle);
}
static void fail(const char *t, const char *detalle) {
    printf("[%s] FAIL %s\n", t, detalle);
    fallos++;
}

/* El manejador puede correr justo después de que write() vuelva; se espera
 * hasta 300 ms a que la entrega ocurra antes de declarar FAIL. */
static int espera_sigpipe(void) {
    struct timespec ts = {0, 20 * 1000 * 1000};
    for (int i = 0; i < 15 && g_sigpipe == 0; i++) nanosleep(&ts, NULL);
    return g_sigpipe > 0;
}

/* T1: capacidad y EAGAIN en escritura no bloqueante. */
static void t1_capacidad(void) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-1", "pipe() errno"); return; }
    fcntl(p[1], F_SETFL, O_NONBLOCK);
    static unsigned char bloque[4096];
    memset(bloque, 0xA5, sizeof bloque);
    long escritos = 0;
    int vio_eagain = 0;
    for (;;) {
        ssize_t n = write(p[1], bloque, sizeof bloque);
        if (n > 0) { escritos += n; continue; }
        if (n < 0 && errno == EAGAIN) { vio_eagain = 1; break; }
        fail("T-P3-1", "write inesperado");
        close(p[0]); close(p[1]);
        return;
    }
    fcntl(p[0], F_SETFL, O_NONBLOCK);
    long leidos = 0;
    for (;;) {
        ssize_t n = read(p[0], bloque, sizeof bloque);
        if (n > 0) { leidos += n; continue; }
        if (n < 0 && errno == EAGAIN) break;
        fail("T-P3-1", "read inesperado");
        close(p[0]); close(p[1]);
        return;
    }
    char d[96];
    snprintf(d, sizeof d, "escritos=%ld leidos=%ld eagain=%d", escritos, leidos, vio_eagain);
    if (vio_eagain && escritos > 0 && leidos == escritos) ok("T-P3-1", d);
    else fail("T-P3-1", d);
    close(p[0]); close(p[1]);
}

/* T2: integridad del flujo con escrituras cortas y parciales (7 bytes). */
static void t2_integridad(void) {
    enum { TOTAL = 100000 }; /* mayor que la capacidad típica (65536): fuerza EAGAIN */
    static unsigned char salida[TOTAL], entrada[TOTAL];
    for (int i = 0; i < TOTAL; i++) salida[i] = (unsigned char)(i * 7 + 3);
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-2", "pipe() errno"); return; }
    fcntl(p[1], F_SETFL, O_NONBLOCK);
    fcntl(p[0], F_SETFL, O_NONBLOCK);
    long enviados = 0, recibidos = 0;
    int vio_eagain = 0;
    while (enviados < TOTAL) {
        size_t falta = (size_t)(TOTAL - enviados);
        size_t trozo = falta < 7 ? falta : 7;
        ssize_t n = write(p[1], salida + enviados, trozo);
        if (n > 0) { enviados += n; continue; }
        if (n < 0 && errno == EAGAIN) {
            /* tubería llena: drenar en orden y seguir acumulando parciales */
            vio_eagain = 1;
            ssize_t r = read(p[0], entrada + recibidos, 512);
            if (r <= 0) { fail("T-P3-2", "drenaje falló"); close(p[0]); close(p[1]); return; }
            recibidos += r;
            continue;
        }
        fail("T-P3-2", "write inesperado");
        close(p[0]); close(p[1]);
        return;
    }
    while (recibidos < TOTAL) {
        ssize_t r = read(p[0], entrada + recibidos, (size_t)(TOTAL - recibidos));
        if (r > 0) { recibidos += r; continue; }
        if (r < 0 && errno == EAGAIN) break;
        if (r == 0) break;
        fail("T-P3-2", "read inesperado");
        close(p[0]); close(p[1]);
        return;
    }
    char d[96];
    snprintf(d, sizeof d, "enviados=%ld recibidos=%ld eagain=%d iguales=%d",
             enviados, recibidos, vio_eagain,
             (recibidos == TOTAL && memcmp(salida, entrada, TOTAL) == 0));
    if (enviados == TOTAL && recibidos == TOTAL && vio_eagain
        && memcmp(salida, entrada, TOTAL) == 0) ok("T-P3-2", d);
    else fail("T-P3-2", d);
    close(p[0]); close(p[1]);
}

/* T3: EPIPE + manejador SIGPIPE en escritura sin lectores. */
static void t3_sigpipe_manejador(void) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-3", "pipe() errno"); return; }
    close(p[0]);
    g_sigpipe = 0;
    struct sigaction sa, vieja;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = manejador;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGPIPE, &sa, &vieja);
    errno = 0;
    ssize_t r = write(p[1], "x", 1);
    int e = errno;
    int entregado = espera_sigpipe();
    sigaction(SIGPIPE, &vieja, NULL);
    char d[96];
    snprintf(d, sizeof d, "write=%zd errno=%d sigpipe=%d", r, e, entregado);
    if (r == -1 && e == EPIPE && entregado) ok("T-P3-3", d);
    else fail("T-P3-3", d);
    close(p[1]);
}

/* T4: SIGPIPE bloqueada → EPIPE y señal pendiente. */
static void t4_sigpipe_bloqueada(void) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-4", "pipe() errno"); return; }
    close(p[0]);
    struct sigaction sa, vieja;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = manejador;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGPIPE, &sa, &vieja); /* instalado ANTES de desbloquear */
    sigset_t conj, mask_vieja, pend;
    sigemptyset(&conj);
    sigaddset(&conj, SIGPIPE);
    sigprocmask(SIG_BLOCK, &conj, &mask_vieja);
    g_sigpipe = 0;
    errno = 0;
    ssize_t r = write(p[1], "x", 1);
    int e = errno;
    sigpending(&pend);
    int pendiente = sigismember(&pend, SIGPIPE);
    sigprocmask(SIG_SETMASK, &mask_vieja, NULL); /* entrega al volver */
    int entregado = espera_sigpipe();
    sigaction(SIGPIPE, &vieja, NULL);
    char d[96];
    snprintf(d, sizeof d, "write=%zd errno=%d pending=%d entregada=%d", r, e, pendiente, entregado);
    if (r == -1 && e == EPIPE && pendiente == 1 && entregado) ok("T-P3-4", d);
    else fail("T-P3-4", d);
    close(p[1]);
}

/* T5: SIGPIPE ignorada → EPIPE sin morir. */
static void t5_sigpipe_ignorada(void) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-5", "pipe() errno"); return; }
    close(p[0]);
    sighandler_t vieja = signal(SIGPIPE, SIG_IGN);
    errno = 0;
    ssize_t r = write(p[1], "x", 1);
    int e = errno;
    signal(SIGPIPE, vieja);
    char d[64];
    snprintf(d, sizeof d, "write=%zd errno=%d", r, e);
    if (r == -1 && e == EPIPE) ok("T-P3-5", d);
    else fail("T-P3-5", d);
    close(p[1]);
}

/* T6: O_NONBLOCK compartido entre dup() y fork() (descripción abierta). */
static void t6_dup_fork_flags(void) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-6", "pipe() errno"); return; }
    int fdw = p[1];
    int fdw2 = dup(fdw);
    if (fdw2 < 0) { fail("T-P3-6", "dup() errno"); close(p[0]); close(fdw); return; }
    fcntl(fdw, F_SETFL, O_NONBLOCK);
    int visto_dup = (fcntl(fdw2, F_GETFL) & O_NONBLOCK) != 0;
    pid_t h = fork();
    if (h == 0) {
        int visto_hijo = (fcntl(fdw, F_GETFL) & O_NONBLOCK) != 0;
        fcntl(fdw, F_SETFL, 0); /* limpiar en el hijo debe verse en el padre */
        if (!visto_hijo) _exit(2);
        ssize_t _n = write(fdw2, "HIJO", 4);
        _exit(_n == 4 ? 0 : 3);
    }
    int st = 0;
    waitpid(h, &st, 0);
    int visto_tras_hijo = (fcntl(fdw, F_GETFL) & O_NONBLOCK) == 0;
    char buf[8] = {0};
    ssize_t n = read(p[0], buf, sizeof buf);
    char d[112];
    snprintf(d, sizeof d, "dup=%d hijo=%d tras_hijo_sin_oblo=%d leidos=%zd datos=%.4s",
             visto_dup, WIFEXITED(st) ? WEXITSTATUS(st) : -1, visto_tras_hijo, n, buf);
    if (visto_dup && WIFEXITED(st) && WEXITSTATUS(st) == 0 && visto_tras_hijo
        && n == 4 && memcmp(buf, "HIJO", 4) == 0) ok("T-P3-6", d);
    else fail("T-P3-6", d);
    close(p[0]); close(fdw); close(fdw2);
}

/* modo hijo para T7: se ejecuta tras execve. */
static int modo_hijo_exec(void) {
    const char *estado7;
    errno = 0;
    ssize_t r = write(7, "X", 1);
    if (r == -1 && errno == EBADF) estado7 = "EBADF";
    else estado7 = "ABIERTO";
    char msg[32];
    int n = snprintf(msg, sizeof msg, "H7=%s", estado7);
    if (write(8, msg, (size_t)n) != n) return 2;
    return 0;
}

/* T7: FD_CLOEXEC — dup lo limpia, fork lo conserva, exec lo cierra. */
static void t7_cloexec(const char *self) {
    int p[2];
    if (pipe(p) != 0) { fail("T-P3-7", "pipe() errno"); return; }
    fcntl(p[1], F_SETFD, FD_CLOEXEC);
    int visto_set = fcntl(p[1], F_GETFD) & FD_CLOEXEC;
    int fd_dup = dup(p[1]);
    int visto_dup = (fd_dup >= 0) ? (fcntl(fd_dup, F_GETFD) & FD_CLOEXEC) : -1;
    pid_t h = fork();
    if (h == 0) {
        int visto_hijo = fcntl(p[1], F_GETFD) & FD_CLOEXEC;
        if (!visto_hijo) _exit(2);
        if (dup2(p[1], 7) < 0) _exit(3);
        fcntl(7, F_SETFD, FD_CLOEXEC);
        if (dup2(p[1], 8) < 0) _exit(4);
        fcntl(8, F_SETFD, 0);
        close(p[0]); close(p[1]);
        if (fd_dup > 8) close(fd_dup);
        char *argv[] = {(char *)self, (char *)"hijo-cloexec", NULL};
        execv(self, argv);
        _exit(5);
    }
    close(p[1]);
    if (fd_dup >= 0) close(fd_dup);
    char buf[64] = {0};
    ssize_t n = read(p[0], buf, sizeof buf - 1);
    int st = 0;
    waitpid(h, &st, 0);
    char d[128];
    snprintf(d, sizeof d, "set=%d dup=%d hijo=%d exec=%zd '%s'",
             visto_set != 0, visto_dup, WIFEXITED(st) ? WEXITSTATUS(st) : -1, n, buf);
    if (visto_set && visto_dup == 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0
        && n > 0 && strcmp(buf, "H7=EBADF") == 0) ok("T-P3-7", d);
    else fail("T-P3-7", d);
    close(p[0]);
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "hijo-cloexec") == 0) return modo_hijo_exec();
    if (argc > 0 && argv[0] != NULL) ruta_self = argv[0];
    setvbuf(stdout, NULL, _IONBF, 0); /* sin pérdida de trazas si muere una señal */
    alarm(60); /* vigilancia: ninguna espera debe colgar la sesión */

    t1_capacidad();
    t2_integridad();
    t3_sigpipe_manejador();
    t4_sigpipe_bloqueada();
    t5_sigpipe_ignorada();
    t6_dup_fork_flags();
    t7_cloexec(ruta_self);

    printf("[T-P3] fallos=%d %s\n", fallos, fallos == 0 ? "PASS" : "FAIL");
    return fallos == 0 ? 0 : 1;
}
