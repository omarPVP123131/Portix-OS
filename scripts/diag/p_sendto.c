/* p_sendto.c — riguroso de socketpair/sendto (Hito 2, Fase C, pendiente 1).
 *
 * Cubre: longitud cero (send/sendto, búfer válido y NULL) → 0; transferencia
 * grande con conteo de parciales; MSG_NOSIGNAL (EPIPE SIN SIGPIPE); envío sin
 * MSG_NOSIGNAL (SIGPIPE + EPIPE); O_NONBLOCK/SOCK_NONBLOCK (EAGAIN al llenar,
 * drenaje y reanudación); y MSG_DONTWAIT en recepción.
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
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0x4000
#endif

static volatile sig_atomic_t g_sigpipe;
static int fallos = 0;

static void manejador(int s) { (void)s; g_sigpipe++; }

static void ok(const char *t, const char *detalle) {
    printf("[%s] PASS %s\n", t, detalle);
}
static void fail(const char *t, const char *detalle) {
    printf("[%s] FAIL %s\n", t, detalle);
    fallos++;
}

static int espera_sigpipe(void) {
    struct timespec ts = {0, 20 * 1000 * 1000};
    for (int i = 0; i < 15 && g_sigpipe == 0; i++) nanosleep(&ts, NULL);
    return g_sigpipe > 0;
}

/* S1: longitud cero devuelve 0 (búfer válido y NULL). */
static void s1_longitud_cero(void) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) { fail("T-SND-1", "socketpair errno"); return; }
    char x = 'a';
    errno = 0;
    ssize_t a = send(sv[0], &x, 0, 0);
    int ea = errno;
    errno = 0;
    ssize_t b = sendto(sv[0], &x, 0, 0, NULL, 0);
    int eb = errno;
    errno = 0;
    ssize_t c = sendto(sv[0], NULL, 0, 0, NULL, 0);
    int ec = errno;
    char d[112];
    snprintf(d, sizeof d, "send0=%zd(%d) sendto0=%zd(%d) sendtoNULL0=%zd(%d)",
             a, ea, b, eb, c, ec);
    if (a == 0 && b == 0 && c == 0) ok("T-SND-1", d);
    else fail("T-SND-1", d);
    close(sv[0]); close(sv[1]);
}

/* S2: transferencia grande con parciales y conteo exacto (fork + tubería de resultado). */
static void s2_transferencia(void) {
    enum { TOTAL = 256 * 1024 };
    int sv[2], rp[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) { fail("T-SND-2", "socketpair errno"); return; }
    if (pipe(rp) != 0) { fail("T-SND-2", "pipe errno"); close(sv[0]); close(sv[1]); return; }
    static unsigned char salida[3000];
    for (size_t i = 0; i < sizeof salida; i++) salida[i] = (unsigned char)(i * 13 + 1);
    pid_t h = fork();
    if (h == 0) {
        close(sv[0]); close(rp[0]);
        static unsigned char entrada[8192];
        long total = 0;
        int parciales = 0;
        ssize_t ultimo = 0;
        int ultimo_err = 0;
        for (;;) {
            ssize_t r = recv(sv[1], entrada, sizeof entrada, 0);
            ultimo = r;
            if (r > 0) { total += r; if (r < (ssize_t)sizeof entrada) parciales++; continue; }
            if (r < 0) ultimo_err = errno;
            break; /* 0 = EOF; error también corta */
        }
        char msg[112];
        int n = snprintf(msg, sizeof msg, "total=%ld parciales=%d ultimo=%zd err=%d", total, parciales, ultimo, ultimo_err);
        ssize_t _n = write(rp[1], msg, (size_t)n);
        (void)_n;
        _exit(total == TOTAL ? 0 : 1);
    }
    close(sv[1]); close(rp[1]);
    long enviados = 0;
    int errores = 0;
    int err_envio = 0;
    while (enviados < TOTAL) {
        size_t falta = (size_t)(TOTAL - enviados);
        size_t trozo = falta < sizeof salida ? falta : sizeof salida;
        ssize_t n = sendto(sv[0], salida, trozo, 0, NULL, 0);
        if (n > 0) { enviados += n; continue; }
        errores++;
        err_envio = errno;
        break;
    }
    close(sv[0]); /* EOF en el lector */
    char msg[128] = {0};
    ssize_t n = read(rp[0], msg, sizeof msg - 1);
    int st = 0;
    waitpid(h, &st, 0);
    char d[176];
    snprintf(d, sizeof d, "enviados=%ld err=%d seno=%d hijo=%s leido=%zd",
             enviados, errores, err_envio, msg, n);
    if (enviados == TOTAL && errores == 0 && WIFEXITED(st) && WEXITSTATUS(st) == 0
        && n > 0 && strstr(msg, "total=262144") != NULL) ok("T-SND-2", d);
    else fail("T-SND-2", d);
    close(rp[0]);
}

/* S3: MSG_NOSIGNAL → EPIPE sin SIGPIPE (ni manejador ni pendiente). */
static void s3_nosignal(void) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) { fail("T-SND-3", "socketpair errno"); return; }
    close(sv[1]); /* el par entero muere: el extremo queda sin lectores */
    g_sigpipe = 0;
    struct sigaction sa, vieja;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = manejador;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGPIPE, &sa, &vieja);
    errno = 0;
    ssize_t r = sendto(sv[0], "x", 1, MSG_NOSIGNAL, NULL, 0);
    int e = errno;
    struct timespec ts = {0, 100 * 1000 * 1000};
    nanosleep(&ts, NULL); /* margen para una entrega diferida indebida */
    sigset_t pend;
    sigpending(&pend);
    int pendiente = sigismember(&pend, SIGPIPE);
    int manejado = g_sigpipe;
    sigaction(SIGPIPE, &vieja, NULL);
    char d[96];
    snprintf(d, sizeof d, "sendto=%zd errno=%d sigpipe=%d pending=%d", r, e, manejado, pendiente);
    if (r == -1 && e == EPIPE && manejado == 0 && pendiente == 0) ok("T-SND-3", d);
    else fail("T-SND-3", d);
    close(sv[0]);
}

/* S4: sin MSG_NOSIGNAL → SIGPIPE entregado + EPIPE. */
static void s4_sigpipe(void) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) { fail("T-SND-4", "socketpair errno"); return; }
    close(sv[1]);
    g_sigpipe = 0;
    struct sigaction sa, vieja;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = manejador;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGPIPE, &sa, &vieja);
    errno = 0;
    ssize_t r = sendto(sv[0], "x", 1, 0, NULL, 0);
    int e = errno;
    int entregado = espera_sigpipe();
    sigaction(SIGPIPE, &vieja, NULL);
    char d[96];
    snprintf(d, sizeof d, "sendto=%zd errno=%d sigpipe=%d", r, e, entregado);
    if (r == -1 && e == EPIPE && entregado) ok("T-SND-4", d);
    else fail("T-SND-4", d);
    close(sv[0]);
}

/* S5: O_NONBLOCK: llenar hasta EAGAIN, drenar y reanudar; SOCK_NONBLOCK al crear. */
static void s5_no_bloqueante(void) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, sv) != 0) {
        fail("T-SND-5", "socketpair SOCK_NONBLOCK errno");
        return;
    }
    int set_flag = (fcntl(sv[0], F_GETFL) & O_NONBLOCK) != 0;
    static unsigned char bloque[4096];
    memset(bloque, 0x5A, sizeof bloque);
    long enviados = 0;
    int vio_eagain = 0, fallo_raro = 0;
    for (int intento = 0; intento < 8 && !vio_eagain; intento++) {
        for (int k = 0; k < 64; k++) {
            ssize_t n = send(sv[0], bloque, sizeof bloque, MSG_DONTWAIT);
            if (n > 0) { enviados += n; continue; }
            if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) { vio_eagain = 1; break; }
            fallo_raro = 1; break;
        }
    }
    /* drenar el receptor (no bloqueante) */
    static unsigned char dren[8192];
    long drenados = 0;
    for (;;) {
        ssize_t r = recv(sv[1], dren, sizeof dren, 0);
        if (r > 0) { drenados += r; continue; }
        break;
    }
    /* reanudar: debe aceptar de nuevo */
    ssize_t reanuda = send(sv[0], bloque, sizeof bloque, MSG_DONTWAIT);
    char d[144];
    snprintf(d, sizeof d, "set=%d eagain=%d raro=%d enviados=%ld drenados=%ld reanuda=%zd",
             set_flag, vio_eagain, fallo_raro, enviados, drenados, reanuda);
    if (set_flag && vio_eagain && !fallo_raro && enviados > 0 && drenados > 0 && reanuda > 0)
        ok("T-SND-5", d);
    else fail("T-SND-5", d);
    close(sv[0]); close(sv[1]);
}

/* S6: cero con MSG_NOSIGNAL y MSG_DONTWAIT en recepción sobre socket vacío. */
static void s6_dontwait(void) {
    int sv[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv) != 0) { fail("T-SND-6", "socketpair errno"); return; }
    errno = 0;
    ssize_t c = sendto(sv[0], NULL, 0, MSG_NOSIGNAL, NULL, 0);
    int ec = errno;
    char buf[8];
    errno = 0;
    ssize_t r2 = recv(sv[1], buf, sizeof buf, MSG_DONTWAIT);
    int er2 = errno;
    char d[80];
    snprintf(d, sizeof d, "send0=%zd(%d) recv_vacio=%zd(%d)", c, ec, r2, er2);
    if (c == 0 && r2 == -1 && (er2 == EAGAIN || er2 == EWOULDBLOCK))
        ok("T-SND-6", d);
    else fail("T-SND-6", d);
    close(sv[0]); close(sv[1]);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    /* Manejador global: una sonda NUNCA debe morir de SIGPIPE sin informar;
     * los casos S3/S4 instalan y restauran los suyos propios igual que Linux. */
    struct sigaction sa;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = manejador;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGPIPE, &sa, NULL);
    alarm(60);
    s1_longitud_cero();
    s2_transferencia();
    s3_nosignal();
    s4_sigpipe();
    s5_no_bloqueante();
    s6_dontwait();
    printf("[T-SND] fallos=%d %s\n", fallos, fallos == 0 ? "PASS" : "FAIL");
    return fallos == 0 ? 0 : 1;
}
